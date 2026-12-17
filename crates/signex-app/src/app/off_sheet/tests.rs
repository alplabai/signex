//! #3845 through the app: the status bar says "Outside the sheet" while the
//! part on the cursor or a drag is partly outside the sheet's inner border,
//! and a part placed outside it keeps its faint outline until it is moved
//! back inside.

use std::path::PathBuf;

use signex_engine::PlacementPayload;
use signex_types::schematic::{Aabb, Point, SchematicSheet, SelectedItem, SelectedKind};

use crate::app::handlers::canvas::placement_tests::app_with_tool;
use crate::app::state::PlacementKind;
use crate::app::{Signex, Tool};
use crate::canvas::off_sheet::tests::place_boxed_part;

const OUTSIDE: &str = "Outside the sheet";

/// The fixture's sheet in view in the main window, its path and border.
fn sheet_in_view() -> (Signex, iced::window::Id, PathBuf, Aabb) {
    let mut app = app_with_tool(Tool::Select);
    let window = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(window);
    let path = app.document_state.active_path.clone().expect("a sheet");
    let border = app
        .sheet_inner_border(&path)
        .expect("the standard frame draws a border");
    // The canvas has seen the pointer, as its events tell it, so it draws
    // the ghosts on the cursor.
    app.interaction_state.active_canvas().edge_pan.observe(
        Some(iced::Point::new(400.0, 300.0)),
        iced::Size::new(800.0, 600.0),
    );
    (app, window, path, border)
}

/// The boxed part on the cursor, the cursor at `at`.
fn part_on_cursor(app: &mut Signex, path: &std::path::Path, at: Point) {
    let mut fragment = SchematicSheet::default();
    place_boxed_part(&mut fragment, Point::new(0.0, 0.0));
    app.arm_placement_session(
        PlacementPayload::new(fragment),
        path,
        PlacementKind::Part {
            prefix: "R".to_string(),
        },
    );
    app.ui_state.cursor_x = at.x;
    app.ui_state.cursor_y = at.y;
    let _task = app.finish_update();
}

fn status(app: &Signex, window: iced::window::Id) -> Option<String> {
    app.status_activity(window).map(|activity| activity.text)
}

fn middle(border: &Aabb) -> Point {
    Point::new(
        (border.min_x + border.max_x) / 2.0,
        (border.min_y + border.max_y) / 2.0,
    )
}

#[test]
fn the_status_says_outside_the_sheet_while_the_part_on_the_cursor_is_partly_outside() {
    let (mut app, window, path, border) = sheet_in_view();
    // The body is 10 mm wide around the cursor: it straddles the left edge.
    let at = Point::new(border.min_x, middle(&border).y);

    part_on_cursor(&mut app, &path, at);

    assert_eq!(status(&app, window).as_deref(), Some(OUTSIDE));
}

#[test]
fn the_part_on_the_cursor_inside_the_sheet_leaves_the_status_alone() {
    let (mut app, window, path, border) = sheet_in_view();

    part_on_cursor(&mut app, &path, middle(&border));

    assert_ne!(status(&app, window).as_deref(), Some(OUTSIDE));
}

#[test]
fn the_status_says_outside_the_sheet_while_a_drag_is_past_the_border() {
    let (app, window, _path, _border) = sheet_in_view();
    let slot = app.interaction_state.canvas_for_window(window);
    slot.move_behaviour.set(Some(true));

    slot.move_off_sheet.set(true);
    assert_eq!(status(&app, window).as_deref(), Some(OUTSIDE));

    slot.move_off_sheet.set(false);
    assert_eq!(
        status(&app, window).as_deref(),
        Some("Dragging with wires (Alt: plain move)"),
        "back inside, the drag note returns"
    );
}

/// The fixture with its sheet replaced by one holding the boxed part at
/// `at`, measured as `update` measures it.
fn sheet_with_part_at(at: impl Fn(&Aabb) -> Point) -> (Signex, PathBuf, Aabb, uuid::Uuid) {
    let (mut app, _window, path, border) = sheet_in_view();
    let mut sheet = SchematicSheet::default();
    let part = place_boxed_part(&mut sheet, at(&border));
    app.document_state.engines.insert(
        path.clone(),
        signex_engine::Engine::new(sheet).expect("engine"),
    );
    let _task = app.finish_update();
    (app, path, border, part)
}

/// Whether the canvas showing `path` draws an off-sheet outline.
fn has_outline(app: &Signex, path: &std::path::Path) -> bool {
    !app.off_sheet_view(Some(path)).outside.is_empty()
}

#[test]
fn a_part_placed_outside_the_border_keeps_its_outline_until_moved_back_inside() {
    let (mut app, path, border, part) =
        sheet_with_part_at(|border| Point::new(border.max_x, middle(border).y));

    assert_eq!(
        app.placed_off_sheet(&path),
        vec![SelectedItem::new(part, SelectedKind::Symbol)]
    );
    assert!(has_outline(&app, &path), "the dropped part keeps its cue");

    let inside = middle(&border);
    let moved = app.apply_engine_command(
        signex_engine::Command::MoveSymbolAbsolute {
            symbol_id: part,
            x: inside.x,
            y: inside.y,
        },
        true,
        false,
    );
    assert!(moved, "precondition: the part moved");
    let _task = app.finish_update();

    assert!(app.placed_off_sheet(&path).is_empty());
    assert!(!has_outline(&app, &path), "back inside, the cue is gone");
}

#[test]
fn a_part_placed_inside_the_border_has_no_cue() {
    let (app, path, _border, _part) = sheet_with_part_at(middle);

    assert!(app.placed_off_sheet(&path).is_empty());
    assert!(!has_outline(&app, &path));
}

#[test]
fn a_sheet_that_draws_no_border_shows_no_cue_as_erc_checks_none() {
    let (mut app, window, path, border) = sheet_in_view();
    let mut sheet = SchematicSheet::default();
    sheet.frame.show_border = false;
    place_boxed_part(&mut sheet, Point::new(border.max_x, middle(&border).y));
    app.document_state.engines.insert(
        path.clone(),
        signex_engine::Engine::new(sheet).expect("engine"),
    );
    let _task = app.finish_update();

    assert!(app.placed_off_sheet(&path).is_empty());
    part_on_cursor(&mut app, &path, Point::new(border.min_x, middle(&border).y));
    assert_ne!(status(&app, window).as_deref(), Some(OUTSIDE));
}

#[test]
fn the_status_says_nothing_about_a_ghost_the_canvas_does_not_draw() {
    let (mut app, window, path, border) = sheet_in_view();
    part_on_cursor(&mut app, &path, Point::new(border.min_x, middle(&border).y));
    assert_eq!(
        status(&app, window).as_deref(),
        Some(OUTSIDE),
        "precondition"
    );

    // The focus left: the canvas forgot the pointer and draws no ghost.
    app.interaction_state
        .active_canvas()
        .edge_pan
        .forget_pointer();
    assert_ne!(status(&app, window).as_deref(), Some(OUTSIDE));
}

/// The cursor at `at`, measured as `update` measures it.
fn cursor_at(app: &mut Signex, at: Point) {
    app.ui_state.cursor_x = at.x;
    app.ui_state.cursor_y = at.y;
    let _task = app.finish_update();
}

/// A ground port on the cursor, as the Active Bar arms it.
fn ground_port_on_cursor(app: &mut Signex) {
    app.interaction_state.current_tool = Tool::Component;
    app.interaction_state.pending_power = Some(("GND".into(), "power:GND".into()));
    app.interaction_state.active_canvas_mut().ghost_symbol =
        Some(signex_types::schematic::Symbol {
            lib_id: "power:GND".into(),
            value: "GND".into(),
            ..Default::default()
        });
}

#[test]
fn the_status_says_outside_the_sheet_while_a_power_port_ghost_is_partly_outside() {
    let (mut app, window, _path, border) = sheet_in_view();
    ground_port_on_cursor(&mut app);

    cursor_at(&mut app, Point::new(border.min_x - 0.3, middle(&border).y));
    assert_eq!(status(&app, window).as_deref(), Some(OUTSIDE));

    cursor_at(&mut app, middle(&border));
    assert_ne!(status(&app, window).as_deref(), Some(OUTSIDE));
}

#[test]
fn the_status_says_outside_the_sheet_while_a_label_ghost_runs_past_the_border() {
    let (mut app, window, _path, border) = sheet_in_view();
    app.interaction_state.current_tool = Tool::Label;
    app.interaction_state.active_canvas_mut().ghost_label =
        Some(signex_types::schematic::Label::new(
            "SDA",
            Point::new(0.0, 0.0),
            signex_types::schematic::LabelType::Net,
        ));

    // The text starts at the right edge (the grid snap moves it by under
    // a millimetre) and runs past it.
    cursor_at(&mut app, Point::new(border.max_x, middle(&border).y));
    assert_eq!(status(&app, window).as_deref(), Some(OUTSIDE));

    cursor_at(&mut app, middle(&border));
    assert_ne!(status(&app, window).as_deref(), Some(OUTSIDE));
}

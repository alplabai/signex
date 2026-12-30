//! What a click of a sheet tool does today, where no other test says it
//! (#2326, #4418): one undo step per shape, where a click places nothing and
//! whether it says so, and what a table and a harness entry look like.

use signex_types::schematic::{Point, SchDrawing};

use super::placement_tests::{app_with_tool, click, doc, grid, sheet_shape};
use crate::app::{Message, Signex, Tool};
use crate::canvas::CanvasEvent;
use crate::diagnostics::{entries_since, newest_entry_id};

const OFF_CONNECTOR: &str = "Harness entry not placed: click on a harness connector";

fn at(app: &mut Signex, p: Point) {
    click(app, (p.x, p.y));
}

fn double_click(app: &mut Signex, p: Point) {
    let _ = app.update(Message::CanvasEvent(CanvasEvent::DoubleClicked {
        world_x: p.x,
        world_y: p.y,
        screen_x: 0.0,
        screen_y: 0.0,
    }));
}

#[test]
fn a_circle_an_arc_a_polyline_and_a_curve_are_each_one_undo_step() {
    let points = [
        grid(8.0, 8.0),
        grid(12.0, 14.0),
        grid(20.0, 8.0),
        grid(26.0, 14.0),
    ];
    for (tool, clicks) in [
        (Tool::Circle, 2),
        (Tool::Arc, 3),
        (Tool::Bezier, 4),
        (Tool::Polyline, 3),
    ] {
        let mut app = app_with_tool(tool);
        let empty = sheet_shape(&app);
        for p in &points[..clicks] {
            at(&mut app, *p);
        }
        if tool == Tool::Polyline {
            double_click(&mut app, points[clicks - 1]);
        }
        assert_eq!(doc(&app).drawings.len(), 1, "{tool:?}");
        assert!(app.apply_engine_undo(true), "{tool:?}");
        assert_eq!(sheet_shape(&app), empty, "{tool:?} undone");
    }
}

/// Both clicks on one point: no circle, no undo step and no word about it.
#[test]
fn a_circle_too_small_to_see_is_not_placed_and_says_nothing() {
    let _ = crate::diagnostics::init_logging();
    let mut app = app_with_tool(Tool::Circle);
    let empty = sheet_shape(&app);
    at(&mut app, grid(8.0, 8.0));
    let mark = newest_entry_id();
    at(&mut app, grid(8.0, 8.0));

    assert_eq!(sheet_shape(&app), empty);
    assert!(!app.apply_engine_undo(true), "no undo step");
    let said = entries_since(mark).entries;
    assert!(
        said.iter().all(|entry| !entry.message.contains("ircle")),
        "{said:?}"
    );
}

#[test]
fn a_table_click_places_three_empty_rows_and_columns_and_ends_the_tool() {
    let mut app = app_with_tool(Tool::Table);
    at(&mut app, grid(8.0, 16.0));
    let [SchDrawing::Table(table)] = doc(&app).drawings.as_slice() else {
        panic!("one table");
    };
    assert_eq!(table.position, grid(8.0, 16.0));
    assert_eq!(table.columns.len(), 3);
    assert_eq!(table.rows, vec![vec![String::new(); 3]; 3]);
    assert_eq!(app.interaction_state.current_tool, Tool::Select);
}

#[test]
fn a_harness_entry_click_off_every_connector_places_nothing_and_says_so() {
    let _ = crate::diagnostics::init_logging();
    let mut app = app_with_tool(Tool::HarnessEntry);
    let empty = sheet_shape(&app);
    let mark = newest_entry_id();
    at(&mut app, grid(8.0, 8.0));

    assert_eq!(sheet_shape(&app), empty);
    assert!(!app.apply_engine_undo(true), "no undo step");
    let said = entries_since(mark).entries;
    assert!(
        said.iter()
            .any(|entry| entry.message.contains(OFF_CONNECTOR)),
        "{said:?}"
    );
}

/// Without a definition the entries are `ENTRY_1`, `ENTRY_2`; each click is
/// one undo step.
#[test]
fn a_harness_entry_click_names_the_entry_and_is_one_undo_step() {
    let mut app = app_with_tool(Tool::HarnessConnector);
    at(&mut app, grid(8.0, 8.0));
    at(&mut app, grid(20.0, 8.0));
    app.interaction_state.current_tool = Tool::HarnessEntry;
    let bare = sheet_shape(&app);
    at(&mut app, grid(8.0, 9.0));
    let one = sheet_shape(&app);
    at(&mut app, grid(8.0, 12.0));

    let connector = &doc(&app).harness.connectors[0];
    let mut names: Vec<&str> = (connector.entries.iter())
        .map(|entry| entry.name.as_str())
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["ENTRY_1", "ENTRY_2"]);
    assert!(app.apply_engine_undo(true));
    assert_eq!(sheet_shape(&app), one);
    assert!(app.apply_engine_undo(true));
    assert_eq!(sheet_shape(&app), bare);
}

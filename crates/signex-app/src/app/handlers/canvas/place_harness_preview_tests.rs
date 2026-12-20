//! The Harness Connector tool previews the connector its click places
//! (#4142): with the first click down, the one the second click commits;
//! before it, the default connector at the cursor.

use signex_types::schematic::{
    DEFAULT_HARNESS_CONNECTOR_WIDTH_MM, FALLBACK_HARNESS_TYPE, HarnessConnector, Point,
};

use super::placement_tests::{app_with_tool, click, doc, grid};
use crate::app::{Message, Signex, Tool, ToolMessage};

fn pick(app: &mut Signex, tool: Tool) {
    let _ = app.update(Message::Tool(ToolMessage::SelectTool(tool)));
}

/// An empty snapping sheet with the Harness Connector tool picked.
fn armed() -> Signex {
    let mut app = app_with_tool(Tool::Select);
    pick(&mut app, Tool::HarnessConnector);
    app
}

fn preview_at(app: &Signex, cursor: Point) -> Option<HarnessConnector> {
    app.interaction_state
        .active_canvas()
        .harness_connector_preview(cursor)
}

/// `c` with its ids cleared: the preview and the placement draw their own.
fn without_ids(mut c: HarnessConnector) -> HarnessConnector {
    c.uuid = uuid::Uuid::nil();
    for entry in &mut c.entries {
        entry.uuid = uuid::Uuid::nil();
    }
    c
}

#[test]
fn the_previewed_connector_is_the_one_the_second_click_places() {
    let anchor = grid(40.0, 40.0);
    let right = grid(52.0, 40.0);
    let left = grid(30.0, 40.0);
    let below = grid(40.0, 55.0);
    for cursor in [right, left, below] {
        let mut app = armed();
        click(&mut app, (anchor.x, anchor.y));
        let previewed = preview_at(&app, cursor).expect("the tool shows a connector");
        click(&mut app, (cursor.x, cursor.y));
        let placed = doc(&app).harness.connectors.last().cloned();
        let placed = placed.expect("the second click places a connector");
        assert_eq!(
            without_ids(previewed),
            without_ids(placed),
            "cursor at {cursor:?}"
        );
    }
}

#[test]
fn before_the_first_click_the_default_connector_follows_the_cursor() {
    let mut app = armed();
    for cursor in [grid(10.0, 10.0), grid(33.0, 21.0)] {
        let c = preview_at(&app, cursor).expect("the tool shows a connector");
        assert_eq!(c.position, cursor, "its body's corner is on the cursor");
        assert!(
            (c.width - DEFAULT_HARNESS_CONNECTOR_WIDTH_MM).abs() < 1e-9,
            "the default width: {}",
            c.width
        );
        assert_eq!(c.rotation, 0.0, "the tip points right");
        assert_eq!(c.harness_type, FALLBACK_HARNESS_TYPE);
    }
    pick(&mut app, Tool::Select);
    assert!(
        preview_at(&app, grid(10.0, 10.0)).is_none(),
        "another tool shows no connector"
    );
}

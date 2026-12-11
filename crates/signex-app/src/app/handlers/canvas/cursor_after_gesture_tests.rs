//! #3846: after a click that ends a wire, a bus segment or a shape, the tool
//! stays armed, so the canvas keeps the OS crosshair and draws its placement
//! X at the pointer. Driven through `Signex::update`.

use iced::widget::canvas::Program as _;
use iced::{Point as P, Rectangle, mouse};

use super::super::super::*;
use super::placement_tests::{app_with_tool, click, grid};

const BOUNDS: Rectangle = Rectangle {
    x: 0.0,
    y: 0.0,
    width: 400.0,
    height: 300.0,
};

/// The OS cursor the canvas asks for and whether it draws the placement X,
/// with the pointer over it.
fn cursor(app: &Signex) -> (mouse::Interaction, bool) {
    let window = iced::window::Id::unique();
    let canvas = crate::canvas::SchematicCanvas::new(
        app.interaction_state.active_canvas(),
        app.canvas_view_prefs(window),
    );
    let state = crate::canvas::CanvasState::default();
    let over = mouse::Cursor::Available(P::new(200.0, 150.0));
    let interaction = canvas.mouse_interaction(&state, BOUNDS, over);
    (interaction, canvas.shows_placement_x())
}

fn at(i: f64, j: f64) -> (f64, f64) {
    let p = grid(i, j);
    (p.x, p.y)
}

#[test]
fn the_cursor_stays_after_each_click_of_a_multi_click_tool() {
    for tool in [Tool::Wire, Tool::Bus, Tool::Line, Tool::Rectangle] {
        let mut app = app_with_tool(tool);
        assert_eq!(
            cursor(&app),
            (mouse::Interaction::Crosshair, true),
            "{tool:?} armed"
        );
        click(&mut app, at(0.0, 0.0));
        assert_eq!(
            cursor(&app),
            (mouse::Interaction::Crosshair, true),
            "{tool:?} first click"
        );
        click(&mut app, at(8.0, 0.0));
        assert_eq!(
            app.interaction_state.current_tool, tool,
            "{tool:?} stays armed"
        );
        assert_eq!(
            cursor(&app),
            (mouse::Interaction::Crosshair, true),
            "{tool:?} second click"
        );
    }
}

/// The wire's second click places it and ends it; the X stays for the next.
#[test]
fn a_placed_wire_keeps_the_placement_x() {
    let mut app = app_with_tool(Tool::Wire);
    click(&mut app, at(0.0, 0.0));
    click(&mut app, at(8.0, 0.0));
    let doc = super::placement_tests::doc(&app);
    assert_eq!(doc.wires.len(), 1, "the segment is placed");
    assert!(!app.interaction_state.wire_drawing, "and the wire ended");
    assert_eq!(cursor(&app), (mouse::Interaction::Crosshair, true));
}

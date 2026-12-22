//! The two-click tools preview the object their next click places (#4142):
//! the drawing tools with the form's width and fill, the directive regions
//! and the sheet symbol; the routing preview of a bus and a harness wire in
//! the placed colour and width.

use signex_types::schematic::{FillType, Point, SchematicSheet};

use super::placement_tests::{app_with_tool, click, doc, grid, shape_of};
use crate::app::{Message, ProjectMsg, Signex, Tool, ToolMessage};
use crate::panels::{PrePlacementData, PrePlacementKind};

/// A form giving shapes a width and a fill other than the defaults.
fn styled(app: &mut Signex) {
    let kind = PrePlacementKind::Rectangle;
    let mut pre = PrePlacementData::new("tool".into(), kind, String::new(), 0.0, 0.0);
    pre.shape_width_mm = 0.4;
    pre.shape_fill = FillType::Outline;
    app.document_view.panel_ctx.pre_placement = Some(pre);
}

fn previewed(app: &Signex, cursor: Point) -> Option<SchematicSheet> {
    app.interaction_state
        .active_canvas()
        .shape_preview_sheet(cursor)
}

/// The drawings, directives and sheet symbols of `sheet`, ids removed.
fn objects(sheet: &SchematicSheet) -> serde_json::Value {
    let only = SchematicSheet {
        drawings: sheet.drawings.clone(),
        directives: sheet.directives.clone(),
        child_sheets: sheet.child_sheets.clone(),
        ..SchematicSheet::default()
    };
    shape_of(&only)
}

/// `tool` with `clicks` down shows at `last` the object a click there
/// places.
fn assert_preview_is_placed(tool: Tool, clicks: &[Point], last: Point) {
    let mut app = app_with_tool(tool);
    styled(&mut app);
    for p in clicks {
        click(&mut app, (p.x, p.y));
    }
    let preview = previewed(&app, last).expect("the tool shows an object");
    click(&mut app, (last.x, last.y));
    assert_eq!(objects(&preview), objects(doc(&app)), "{tool:?}");
}

#[test]
fn line_rectangle_and_circle_preview_the_shape_with_the_form_s_width_and_fill() {
    let anchor = grid(8.0, 8.0);
    for tool in [Tool::Line, Tool::Rectangle, Tool::Circle] {
        assert_preview_is_placed(tool, &[anchor], grid(20.0, 14.0));
        assert_preview_is_placed(tool, &[anchor], grid(2.0, 3.0));
    }
}

#[test]
fn with_two_points_down_the_arc_preview_is_the_arc_the_third_click_places() {
    let (start, mid) = (grid(8.0, 16.0), grid(12.0, 20.0));
    assert_preview_is_placed(Tool::Arc, &[start, mid], grid(16.0, 16.0));

    let mut app = app_with_tool(Tool::Arc);
    click(&mut app, (start.x, start.y));
    assert!(
        previewed(&app, mid).is_none(),
        "one point down determines no arc yet"
    );
}

#[test]
fn net_blanket_and_compile_mask_preview_the_region_their_second_click_places() {
    for tool in [Tool::Blanket, Tool::CompileMask] {
        assert_preview_is_placed(tool, &[grid(8.0, 8.0)], grid(30.0, 20.0));
    }
}

#[test]
fn place_sheet_previews_the_symbol_its_second_corner_places() {
    let (anchor, corner) = (grid(8.0, 8.0), grid(32.0, 24.0));
    let mut app = app_with_tool(Tool::Sheet);
    click(&mut app, (anchor.x, anchor.y));
    let undersized = grid(9.0, 9.0);
    assert!(
        previewed(&app, undersized).is_none(),
        "under the minimum size the click places no symbol"
    );
    let preview = previewed(&app, corner).expect("a symbol");
    click(&mut app, (corner.x, corner.y));
    // The folder listing the commit waits for: no file beside the sheet.
    let listed = ProjectMsg::SheetFilesListed {
        ticket: 1,
        result: Ok(Vec::new()),
    };
    let _ = app.update(Message::Project(listed));
    assert_eq!(doc(&app).child_sheets.len(), 1, "placed");
    assert_eq!(objects(&preview), objects(doc(&app)));
}

/// The routing preview's colour and width under `tool`, picked as the
/// Active Bar picks it, with the first point down; and the canvas colours.
fn routing_look(tool: Tool) -> (iced::Color, f32, f32, signex_types::theme::CanvasColors) {
    let mut app = app_with_tool(Tool::Select);
    let _ = app.update(Message::Tool(ToolMessage::SelectTool(tool)));
    click(&mut app, (0.0, 0.0));
    let window = iced::window::Id::unique();
    let prefs = app.canvas_view_prefs(window);
    let canvas = crate::canvas::SchematicCanvas::new(app.interaction_state.active_canvas(), prefs);
    let scale = signex_types::schematic::SCHEMATIC_ZOOM_100_SCALE;
    let width = canvas.placed_wire_stroke_px(scale);
    let placed = |mm: f64| {
        signex_types::schematic::stroke_px(mm as f32, scale, prefs.device_px_per_logical_px)
    };
    let harness = placed(signex_types::schematic::SCHEMATIC_HARNESS_STROKE_MM);
    let color = canvas.placed_wire_color();
    (color, width, harness, prefs.canvas_colors)
}

#[test]
fn a_harness_wire_previews_in_the_harness_colour_and_width() {
    let (color, width, harness_width, colors) = routing_look(Tool::HarnessWire);
    let ink = crate::render_config::to_iced(&colors.harness_color());
    assert_eq!(color, ink, "the harness colour");
    assert_eq!(width, harness_width, "the harness wire's width");
}

#[test]
fn a_bus_previews_in_the_bus_colour() {
    let (color, _, _, colors) = routing_look(Tool::Bus);
    assert_ne!(colors.bus, colors.wire, "the theme tells them apart");
    assert_eq!(color, crate::render_config::to_iced(&colors.bus));
}

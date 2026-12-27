//! The Ellipse, Elliptical Arc and Round Rectangle tools (#1267). Each takes
//! one snapped point per click through the annotation tool's buffer; the
//! last click places one drawing as one undo step. The clicks each tool
//! takes and the shape they give are the shared `CurveTool` in
//! `signex_types`, so the preview, the placement and the symbol editor's
//! gestures agree.

use signex_i18n::{MessageId, ids};
use signex_types::schematic::{CurveShape, CurveTool, FillType, Point, SchCurve, SchDrawing};

use super::super::super::*;
use super::pre_placement_shape;
use crate::app::command::RunShown;
use crate::app::handlers::dock::row_edit::row_edit;

/// The curve tool a schematic `tool` arms; `None` for every other tool.
pub(crate) fn curve_tool_of(tool: Tool) -> Option<CurveTool> {
    match tool {
        Tool::Ellipse => Some(CurveTool::Ellipse),
        Tool::EllipticalArc => Some(CurveTool::EllipticalArc),
        Tool::RoundRectangle => Some(CurveTool::RoundRect),
        _ => None,
    }
}

/// The hint bar's tool name.
pub(super) fn title_id(tool: CurveTool) -> MessageId {
    match tool {
        CurveTool::Ellipse => ids::PROPERTIES_ELLIPSE_TITLE,
        CurveTool::EllipticalArc => ids::PROPERTIES_ELLIPTICAL_ARC_TITLE,
        CurveTool::RoundRect => ids::PROPERTIES_ROUND_RECT_TITLE,
    }
}

/// What the click after `step` clicks does.
pub(super) fn hint_id(tool: CurveTool, step: usize) -> MessageId {
    match (tool, step) {
        (CurveTool::Ellipse, 0) => ids::CANVAS_HINT_ELLIPSE_CENTER,
        (CurveTool::Ellipse, _) => ids::CANVAS_HINT_ELLIPSE_CORNER,
        (CurveTool::RoundRect, 0) => ids::CANVAS_HINT_ROUND_RECT_FIRST,
        (CurveTool::RoundRect, _) => ids::CANVAS_HINT_ROUND_RECT_SECOND,
        (CurveTool::EllipticalArc, 0) => ids::CANVAS_HINT_ARC_CENTER,
        (CurveTool::EllipticalArc, 1) => ids::CANVAS_HINT_ARC_RADIUS_X,
        (CurveTool::EllipticalArc, 2) => ids::CANVAS_HINT_ARC_RADIUS_Y,
        (CurveTool::EllipticalArc, 3) => ids::CANVAS_HINT_ARC_START,
        (CurveTool::EllipticalArc, _) => ids::CANVAS_HINT_ARC_END,
    }
}

impl Signex {
    pub(super) fn curve_tool_point(&mut self, tool: CurveTool, p: Point) {
        curve_tool_point(self, tool, p)
    }

    /// A curve belongs to the window of its first click, as a dimension does
    /// (#3251): a click from another window drops the held points and their
    /// preview there, so the click starts a new curve in its own window.
    /// Main's own slot is out of reach while a window acts:
    /// `end_main_canvas_work` clears it.
    fn drop_curve_of_another_window(&mut self) {
        drop_curve_of_another_window(self)
    }

    /// Place `shape` as one drawing and one undo step: the id it got, or
    /// `None` when nothing was placed. An open arc takes no fill.
    pub(crate) fn place_curve_at(
        &mut self,
        shape: CurveShape,
        width: f64,
        fill: FillType,
    ) -> Option<uuid::Uuid> {
        place_curve_at(self, shape, width, fill)
    }
}

fn curve_tool_point(app: &mut Signex, tool: CurveTool, p: Point) {
    app.drop_curve_of_another_window();
    let acting_window = app.interaction_state.acting_window;
    let state = &mut app.interaction_state.annotation_tool;
    if state.points.is_empty() {
        state.first_point_window = acting_window;
    }
    let points = &mut state.points;
    points.push(p);
    let clicked = if points.len() >= tool.clicks() {
        std::mem::take(points)
    } else {
        Vec::new()
    };
    // A shape with no visible size is not placed; the tool starts over.
    if let Some(shape) = tool.placed(&clicked) {
        let (width, fill) = pre_placement_shape(&app.document_state, &app.document_view);
        app.place_curve_at(shape, width, fill);
    }
    app.sync_annotation_draft();
}

fn drop_curve_of_another_window(app: &mut Signex) {
    let state = &mut app.interaction_state;
    if !state.are_points_held_elsewhere() {
        return;
    }
    let tool = &mut state.annotation_tool;
    let owner = tool.first_point_window;
    tool.points.clear();
    if let Some(slot) = owner.and_then(|id| state.canvases.get_mut(&id)) {
        slot.annotation_draft = None;
        slot.clear_overlay_cache();
    }
}

fn place_curve_at(
    app: &mut Signex,
    shape: CurveShape,
    width: f64,
    fill: FillType,
) -> Option<uuid::Uuid> {
    let mut curve = SchCurve::new(uuid::Uuid::now_v7(), shape, width);
    if shape.is_closed() {
        curve.fill = fill;
    }
    let id = curve.uuid;
    row_edit(
        app,
        RunShown::PLACED,
        vec![signex_engine::Command::PlaceSchDrawing {
            drawing: SchDrawing::Curve(curve),
        }],
    )
    .then_some(id)
}

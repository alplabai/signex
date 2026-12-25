//! The drawing-shape tools (Line, Rectangle, Circle, Arc, Polyline): one
//! point-by-point state machine behind a click, a double-click and Enter.

use signex_types::schematic::Point;

use super::super::super::*;
use super::pre_placement_shape;
use crate::canvas::ShapePreviewKind;

/// Which gesture delivered the point to a shape tool.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ClickKind {
    Click,
    DoubleClick,
}

/// A double-click within this distance (mm) of the last polyline vertex adds
/// no vertex of its own.
const POLYLINE_DUPLICATE_MM: f64 = 0.01;

impl Signex {
    /// Feed one snapped point to a shape tool. `false` when `tool` draws no
    /// shape, so the caller handles the click itself.
    ///
    /// A double-click replaces the second click of a two-click shape, so it
    /// commits exactly as a click does but never seeds an anchor, and it
    /// closes a polyline.
    pub(super) fn shape_tool_point(&mut self, tool: Tool, p: Point, kind: ClickKind) -> bool {
        shape_tool_point(self, tool, p, kind)
    }

    /// Place the buffered polyline vertices as one drawing, and empty the
    /// buffer. The caller has checked there are at least two.
    pub(crate) fn commit_polyline(&mut self) {
        commit_polyline(self)
    }

    /// Re-take an anchored shape's width and fill from the form, so a shape
    /// paused by Tab previews the values edited meanwhile on resume.
    pub(crate) fn refresh_shape_anchor(&mut self) {
        refresh_shape_anchor(self)
    }
}

/// The polyline a finishing double-click at `cursor` places after `points`,
/// with `width` and `fill`: the Polyline tool's preview (#4142). `None` when
/// that click places nothing.
pub(crate) fn previewed_polyline(
    points: &[Point],
    cursor: Point,
    width: f64,
    fill: signex_types::schematic::FillType,
) -> Option<signex_types::schematic::SchDrawing> {
    let mut points = points.to_vec();
    if !repeats_last(&points, cursor) {
        points.push(cursor);
    }
    (points.len() >= 2)
        .then(|| crate::app::polyline_drawing(uuid::Uuid::nil(), points, width, fill))
}

/// Whether `p` lies on the last of `points`, so a double-click there adds no
/// vertex of its own.
fn repeats_last(points: &[Point], p: Point) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() < POLYLINE_DUPLICATE_MM;
    points
        .last()
        .is_some_and(|last| near(last.x, p.x) && near(last.y, p.y))
}

fn shape_tool_point(app: &mut Signex, tool: Tool, p: Point, kind: ClickKind) -> bool {
    let seeds = kind == ClickKind::Click;
    match tool {
        Tool::Line => match app.interaction_state.shape_anchor.take() {
            None if seeds => anchor_shape(app, tool, p),
            None => {}
            Some(start) => {
                let (width, _) = pre_placement_shape(&app.document_state, &app.document_view);
                app.place_line_at(start, p, width);
                // Chained segments share the vertex just placed.
                anchor_shape(app, tool, p);
            }
        },
        Tool::Rectangle => match app.interaction_state.shape_anchor.take() {
            None if seeds => anchor_shape(app, tool, p),
            None => {}
            Some(start) => {
                let (width, fill) = pre_placement_shape(&app.document_state, &app.document_view);
                app.place_rect_at(start, p, width, fill);
                app.set_shape_anchor(None);
            }
        },
        Tool::Circle => match app.interaction_state.shape_anchor.take() {
            None if seeds => anchor_shape(app, tool, p),
            None => {}
            Some(center) => {
                // A radius too small to see is not placed.
                let radius = (p.x - center.x).hypot(p.y - center.y);
                let (width, fill) = pre_placement_shape(&app.document_state, &app.document_view);
                app.place_circle_at(center, radius, width, fill);
                app.set_shape_anchor(None);
            }
        },
        Tool::Arc => {
            app.interaction_state.arc_points.push(p);
            if app.interaction_state.arc_points.len() >= 3 {
                let pts = std::mem::take(&mut app.interaction_state.arc_points);
                let (width, fill) = pre_placement_shape(&app.document_state, &app.document_view);
                app.place_arc_at([pts[0], pts[1], pts[2]], width, fill);
                app.set_shape_anchor(None);
            } else if let Some(&first) = app.interaction_state.arc_points.first() {
                // The anchor carries the width and fill the preview draws.
                anchor_shape(app, tool, first);
            }
            app.sync_point_buffers_to_canvas();
        }
        Tool::Polyline if seeds => {
            app.interaction_state.polyline_points.push(p);
            app.sync_point_buffers_to_canvas();
            // The anchor carries the width and fill the preview draws.
            anchor_shape(app, tool, p);
        }
        Tool::Polyline => {
            if !repeats_last(&app.interaction_state.polyline_points, p) {
                app.interaction_state.polyline_points.push(p);
            }
            if app.interaction_state.polyline_points.len() >= 2 {
                app.commit_polyline();
            }
            // The canvas drops its vertices and its preview even when the
            // app keeps a lone one.
            let canvas = app.interaction_state.active_canvas_mut();
            canvas.polyline_points.clear();
            canvas.clear_overlay_cache();
            app.set_shape_anchor(None);
        }
        _ => return false,
    }
    true
}

/// Anchor `tool`'s shape at `p`, with the width and fill its commit takes
/// now, so the preview draws the shape the next click places (#4142).
fn anchor_shape(app: &mut Signex, tool: Tool, p: Point) {
    let (width, fill) = pre_placement_shape(&app.document_state, &app.document_view);
    let kind = match tool {
        Tool::Line => ShapePreviewKind::Line { width },
        Tool::Circle => ShapePreviewKind::Circle { width, fill },
        Tool::Arc => ShapePreviewKind::Arc { width, fill },
        Tool::Polyline => ShapePreviewKind::Polyline { width, fill },
        _ => ShapePreviewKind::Rect { width, fill },
    };
    app.set_shape_anchor(Some((p, kind)));
}

fn commit_polyline(app: &mut Signex) {
    let points = std::mem::take(&mut app.interaction_state.polyline_points);
    let (width, fill) = pre_placement_shape(&app.document_state, &app.document_view);
    app.place_polyline_at(points, width, fill);
    app.set_shape_anchor(None);
}

fn refresh_shape_anchor(app: &mut Signex) {
    let tool = app.interaction_state.current_tool;
    let is_shape_tool = matches!(
        tool,
        Tool::Line | Tool::Rectangle | Tool::Circle | Tool::Arc | Tool::Polyline
    );
    let anchor = match app.interaction_state.active_canvas().shape_anchor {
        Some((
            anchor,
            ShapePreviewKind::Line { .. }
            | ShapePreviewKind::Rect { .. }
            | ShapePreviewKind::Circle { .. }
            | ShapePreviewKind::Arc { .. }
            | ShapePreviewKind::Polyline { .. },
        )) if is_shape_tool => anchor,
        _ => return,
    };
    anchor_shape(app, tool, anchor);
}

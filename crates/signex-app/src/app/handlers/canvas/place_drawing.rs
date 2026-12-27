//! Line, rectangle, circle, arc and polyline commits as plain-value methods (#1930).
//! Points are already snapped; `width` and `fill` come from the
//! pre-placement form. The click handler keeps the anchor state.

use signex_types::schematic::{FillType, Point, SchDrawing};

use crate::app::engine_ids::next_app_id;

use super::super::super::*;
use crate::app::command::RunShown;
use crate::app::handlers::dock::row_edit::row_edit;

/// Below this a circle has no visible size and is not placed.
const MIN_CIRCLE_RADIUS_MM: f64 = 0.01;

impl Signex {
    pub(crate) fn place_line_at(&mut self, start: Point, end: Point, width: f64) -> bool {
        place_line_at(self, start, end, width)
    }

    pub(crate) fn place_rect_at(
        &mut self,
        start: Point,
        end: Point,
        width: f64,
        fill: FillType,
    ) -> bool {
        place_rect_at(self, start, end, width, fill)
    }

    /// Not placed (`false`) when `radius` is too small to see.
    pub(crate) fn place_circle_at(
        &mut self,
        center: Point,
        radius: f64,
        width: f64,
        fill: FillType,
    ) -> bool {
        place_circle_at(self, center, radius, width, fill)
    }

    pub(crate) fn place_arc_at(
        &mut self,
        [start, mid, end]: [Point; 3],
        width: f64,
        fill: FillType,
    ) -> bool {
        place_arc_at(self, [start, mid, end], width, fill)
    }

    pub(crate) fn place_polyline_at(
        &mut self,
        points: Vec<Point>,
        width: f64,
        fill: FillType,
    ) -> bool {
        place_polyline_at(self, points, width, fill)
    }

    fn place_drawing(&mut self, drawing: SchDrawing) -> bool {
        place_drawing(self, drawing)
    }
}

/// The line the Line tool places from `start` to `end`; the tool's preview
/// draws the same value (#4142). Each builder takes the new item's id: a
/// click passes one from the app's id source, a preview the nil id.
pub(crate) fn line_drawing(uuid: uuid::Uuid, start: Point, end: Point, width: f64) -> SchDrawing {
    SchDrawing::Line {
        uuid,
        start,
        end,
        width,
        stroke_color: None,
        locked: false,
    }
}

/// The rectangle the Rectangle tool places between two corners.
pub(crate) fn rect_drawing(
    uuid: uuid::Uuid,
    start: Point,
    end: Point,
    width: f64,
    fill: FillType,
) -> SchDrawing {
    SchDrawing::Rect {
        uuid,
        start,
        end,
        width,
        fill,
        stroke_color: None,
        locked: false,
    }
}

/// The polyline the Polyline tool places through `points`; the tool's
/// preview draws the same value (#4142).
pub(crate) fn polyline_drawing(
    uuid: uuid::Uuid,
    points: Vec<Point>,
    width: f64,
    fill: FillType,
) -> SchDrawing {
    SchDrawing::Polyline {
        uuid,
        points,
        width,
        fill,
        stroke_color: None,
        locked: false,
    }
}

/// The circle the Circle tool places; `None` when `radius` is too small to
/// see (or not a number), which places nothing.
pub(crate) fn circle_drawing(
    uuid: uuid::Uuid,
    center: Point,
    radius: f64,
    width: f64,
    fill: FillType,
) -> Option<SchDrawing> {
    if radius.is_nan() || radius <= MIN_CIRCLE_RADIUS_MM {
        return None;
    }
    Some(SchDrawing::Circle {
        uuid,
        center,
        radius,
        width,
        fill,
        stroke_color: None,
        locked: false,
    })
}

/// The arc the Arc tool places through its three clicks.
pub(crate) fn arc_drawing(
    uuid: uuid::Uuid,
    [start, mid, end]: [Point; 3],
    width: f64,
    fill: FillType,
) -> SchDrawing {
    SchDrawing::Arc {
        uuid,
        start,
        mid,
        end,
        width,
        fill,
        stroke_color: None,
        locked: false,
    }
}

fn place_line_at(app: &mut Signex, start: Point, end: Point, width: f64) -> bool {
    app.place_drawing(line_drawing(next_app_id(), start, end, width))
}

fn place_rect_at(app: &mut Signex, start: Point, end: Point, width: f64, fill: FillType) -> bool {
    app.place_drawing(rect_drawing(next_app_id(), start, end, width, fill))
}

fn place_circle_at(
    app: &mut Signex,
    center: Point,
    radius: f64,
    width: f64,
    fill: FillType,
) -> bool {
    match circle_drawing(next_app_id(), center, radius, width, fill) {
        Some(drawing) => app.place_drawing(drawing),
        None => false,
    }
}

fn place_arc_at(
    app: &mut Signex,
    [start, mid, end]: [Point; 3],
    width: f64,
    fill: FillType,
) -> bool {
    app.place_drawing(arc_drawing(next_app_id(), [start, mid, end], width, fill))
}

fn place_polyline_at(app: &mut Signex, points: Vec<Point>, width: f64, fill: FillType) -> bool {
    app.place_drawing(polyline_drawing(next_app_id(), points, width, fill))
}

fn place_drawing(app: &mut Signex, drawing: SchDrawing) -> bool {
    row_edit(
        app,
        RunShown::PLACED,
        vec![signex_engine::Command::PlaceSchDrawing { drawing }],
    )
}

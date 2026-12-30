//! The Bezier tool (#1267): click the start, C1, C2 and the end; the fourth
//! click places one cubic curve. A new curve takes the sheet's drawing
//! colour (no own colour; red only by an explicit pick; DECISIONS
//! 2026-11-19).

use signex_types::schematic::{Point, SchDrawing};

use super::super::super::*;
use super::pre_placement_shape;
use crate::app::command::RunShown;
use crate::app::engine_ids::next_app_id;
use crate::app::handlers::dock::row_edit::row_edit;
use crate::app::state::commands::sheet_drawings::{bezier_from_clicks, drawing_command};

impl Signex {
    pub(super) fn bezier_tool_point(&mut self, p: Point) {
        bezier_tool_point(self, p)
    }
}

fn bezier_tool_point(app: &mut Signex, p: Point) {
    // A curve begun in another window is dropped: this click starts a
    // new one here, as a dimension does (#2842).
    let points = &mut app.take_annotation_point(p).points;
    let clicked = if points.len() >= 4 {
        std::mem::take(points)
    } else {
        Vec::new()
    };
    if let [start, c1, c2, end] = clicked[..] {
        let (width, _) = pre_placement_shape(&app.document_state, &app.document_view);
        let b = bezier_from_clicks(next_app_id(), [start, c1, c2, end], width);
        let command = drawing_command(SchDrawing::Bezier(b));
        row_edit(app, RunShown::PLACED, vec![command]);
    }
    app.sync_annotation_draft();
}

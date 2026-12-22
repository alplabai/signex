//! Previews of an object a click or a grip drag is about to commit (#4142).
//! The object goes into a one-object sheet that is drawn through the sheet's
//! own scene builder, so the preview is exactly what the commit places. A
//! kind previews this way by building its object and calling
//! [`SchematicCanvas::draw_object_preview`].

use super::super::*;
use signex_types::schematic::{HarnessConnector, Point, SchDrawing, SchematicSheet};

use crate::canvas::placement_ghost::PlacementGhost;

impl CanvasSlot {
    /// The connector the Harness Connector tool shows at `cursor` (world mm,
    /// snapped as the click snaps): the one its next click places, or the
    /// default connector at the cursor before the first click. `None` when
    /// the tool is not armed.
    pub(crate) fn harness_connector_preview(&self, cursor: Point) -> Option<HarnessConnector> {
        let template = self.ghost_harness_connector.as_ref()?;
        let anchor = match self.shape_anchor {
            Some((anchor, ShapePreviewKind::HarnessConnector)) => Some(anchor),
            Some(_) => return None,
            None => None,
        };
        Some(crate::app::previewed_connector(anchor, cursor, template))
    }

    /// The one-object sheet a two-click tool shows with its anchor down and
    /// the cursor at `cursor` (world mm, snapped as the click snaps): the
    /// object the next click places. `None` when that click places nothing
    /// or the tool draws no object of the sheet.
    pub(crate) fn shape_preview_sheet(&self, cursor: Point) -> Option<SchematicSheet> {
        let (anchor, kind) = self.shape_anchor?;
        let mut sheet = SchematicSheet::default();
        match kind {
            ShapePreviewKind::Line { width } => {
                let line = crate::app::line_drawing(uuid::Uuid::nil(), anchor, cursor, width);
                sheet.drawings.push(line);
            }
            ShapePreviewKind::Rect { width, fill } => {
                let rect = crate::app::rect_drawing(uuid::Uuid::nil(), anchor, cursor, width, fill);
                sheet.drawings.push(rect);
            }
            ShapePreviewKind::Circle { width, fill } => {
                let radius = (cursor.x - anchor.x).hypot(cursor.y - anchor.y);
                let circle =
                    crate::app::circle_drawing(uuid::Uuid::nil(), anchor, radius, width, fill)?;
                sheet.drawings.push(circle);
            }
            ShapePreviewKind::Arc { width, fill } => {
                let &[start, mid] = self.arc_points.as_slice() else {
                    return None;
                };
                let arc =
                    crate::app::arc_drawing(uuid::Uuid::nil(), [start, mid, cursor], width, fill);
                sheet.drawings.push(arc);
            }
            ShapePreviewKind::Blanket => {
                let blanket = crate::app::blanket_directive(
                    uuid::Uuid::nil(),
                    anchor,
                    cursor,
                    None,
                    Vec::new(),
                );
                sheet.directives.push(blanket);
            }
            ShapePreviewKind::CompileMask => {
                let mask = crate::app::compile_mask_directive(uuid::Uuid::nil(), anchor, cursor);
                sheet.directives.push(mask);
            }
            ShapePreviewKind::ChildSheet { stem_number } => {
                let symbol = crate::app::previewed_child_sheet(anchor, cursor, stem_number)?;
                sheet.child_sheets.push(symbol);
            }
            ShapePreviewKind::Measure
            | ShapePreviewKind::HarnessConnector
            | ShapePreviewKind::Polyline { .. }
            | ShapePreviewKind::Keepout => return None,
        }
        Some(sheet)
    }

    /// The polyline the Polyline tool shows with the cursor at `cursor`
    /// (world mm, snapped as the click snaps): its vertices so far and the
    /// cursor, the polyline a double-click there places. `None` before the
    /// first vertex.
    pub(crate) fn polyline_preview(&self, cursor: Point) -> Option<SchDrawing> {
        let Some((_, ShapePreviewKind::Polyline { width, fill })) = self.shape_anchor else {
            return None;
        };
        crate::app::previewed_polyline(&self.polyline_points, cursor, width, fill)
    }
}

impl SchematicCanvas<'_> {
    /// Draw `fragment` as the sheet draws it, in sheet coordinates.
    pub(in crate::canvas) fn draw_object_preview(
        &self,
        frame: &mut canvas::Frame,
        fragment: SchematicSheet,
    ) {
        let cam = self.camera();
        let camera = crate::schematic_runtime::ScreenTransform {
            offset_x: cam.offset.x,
            offset_y: cam.offset.y,
            scale: cam.scale,
            device_px_per_logical_px: self.prefs.device_px_per_logical_px,
        };
        let ghost = PlacementGhost::new(&signex_engine::PlacementPayload::new(fragment));
        ghost.draw(frame, &camera, (0.0, 0.0), &self.prefs.canvas_colors);
    }

    /// The world point (mm) a click at `cursor_pos` lands on: snapped to the
    /// grid when snapping is on, as the click snaps.
    pub(in crate::canvas) fn snapped_world(
        &self,
        bounds: Rectangle,
        cursor_pos: iced::Point,
    ) -> Point {
        let world = self.camera().screen_to_world(cursor_pos, bounds);
        let (x, y) = crate::canvas::placement_ghost::ghost_anchor(
            (f64::from(world.x), f64::from(world.y)),
            self.prefs.snap_enabled,
            self.prefs.snap_grid_mm,
        );
        Point::new(x, y)
    }

    /// The Harness Connector tool's preview at the snapped cursor.
    pub(in crate::canvas) fn draw_harness_connector_preview(
        &self,
        frame: &mut canvas::Frame,
        bounds: Rectangle,
        cursor_pos: iced::Point,
    ) {
        if self.placement_paused {
            return;
        }
        let cursor = self.snapped_world(bounds, cursor_pos);
        if let Some(connector) = self.harness_connector_preview(cursor) {
            self.draw_object_preview(frame, one_connector_sheet(connector));
        }
    }

    /// The Polyline tool's preview at the snapped cursor, in place of an
    /// outline of the vertices.
    pub(in crate::canvas) fn draw_polyline_preview(
        &self,
        frame: &mut canvas::Frame,
        bounds: Rectangle,
        cursor_pos: iced::Point,
    ) {
        if self.placement_paused {
            return;
        }
        let cursor = self.snapped_world(bounds, cursor_pos);
        if let Some(polyline) = self.polyline_preview(cursor) {
            let mut sheet = SchematicSheet::default();
            sheet.drawings.push(polyline);
            self.draw_object_preview(frame, sheet);
        }
    }

    /// The object the next click of an anchored two-click tool places, at
    /// the snapped cursor.
    pub(in crate::canvas) fn draw_shape_object_preview(
        &self,
        frame: &mut canvas::Frame,
        bounds: Rectangle,
        cursor_pos: iced::Point,
    ) {
        if self.placement_paused {
            return;
        }
        let cursor = self.snapped_world(bounds, cursor_pos);
        if let Some(sheet) = self.shape_preview_sheet(cursor) {
            self.draw_object_preview(frame, sheet);
        }
    }
}

/// A sheet holding only `connector`.
pub(in crate::canvas) fn one_connector_sheet(connector: HarnessConnector) -> SchematicSheet {
    let mut sheet = SchematicSheet::default();
    sheet.harness.connectors.push(connector);
    sheet
}

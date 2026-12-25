use super::super::*;

impl SchematicCanvas<'_> {
    /// The two-click tools' drawing that is not the placed object itself:
    /// the Measure segment, and the box of a sheet symbol still under its
    /// minimum size. Commits on the second click via the tool's branch in
    /// CanvasEvent::Clicked.
    pub(in crate::canvas) fn draw_shape_preview(
        &self,
        frame: &mut canvas::Frame,
        bounds: Rectangle,
        cursor_pos: iced::Point,
    ) {
        let Some((anchor, kind)) = self.shape_anchor else {
            return;
        };
        let cursor = self.snapped_world(bounds, cursor_pos);
        match kind {
            ShapePreviewKind::Measure => self.draw_measure_segment(frame, bounds, anchor, cursor),
            ShapePreviewKind::ChildSheet { stem_number } => {
                if crate::app::previewed_child_sheet(anchor, cursor, stem_number).is_none() {
                    self.draw_corner_box(frame, bounds, anchor, cursor);
                }
            }
            // Drawn whole as the object the next click places
            // (`draw_shape_object_preview`, `draw_harness_connector_preview`),
            // the arc's first leg by `draw_arc_preview`, the polyline by
            // `draw_polyline_preview`, a keepout as its mark by the marks
            // layer.
            ShapePreviewKind::Line { .. }
            | ShapePreviewKind::Rect { .. }
            | ShapePreviewKind::Circle { .. }
            | ShapePreviewKind::Arc { .. }
            | ShapePreviewKind::Polyline { .. }
            | ShapePreviewKind::HarnessConnector
            | ShapePreviewKind::Blanket
            | ShapePreviewKind::CompileMask
            | ShapePreviewKind::Keepout => {}
        }
    }

    /// An amber box from corner `a` to corner `b` (world mm): a rectangle
    /// the click would not place.
    fn draw_corner_box(
        &self,
        frame: &mut canvas::Frame,
        bounds: Rectangle,
        a: signex_types::schematic::Point,
        b: signex_types::schematic::Point,
    ) {
        let cam = self.camera();
        let p_a = cam.world_to_screen(iced::Point::new(a.x as f32, a.y as f32), bounds);
        let p_b = cam.world_to_screen(iced::Point::new(b.x as f32, b.y as f32), bounds);
        let stroke = canvas::Stroke::default()
            .with_color(self.prefs.canvas_ink.amber)
            .with_width(1.5);
        let top_left = iced::Point::new(p_a.x.min(p_b.x), p_a.y.min(p_b.y));
        let size = iced::Size::new(
            (p_a.x - p_b.x).abs().max(0.1),
            (p_a.y - p_b.y).abs().max(0.1),
        );
        frame.stroke(&canvas::Path::rectangle(top_left, size), stroke);
    }

    /// Arc-in-progress preview.
    pub(in crate::canvas) fn draw_arc_preview(
        &self,
        frame: &mut canvas::Frame,
        bounds: Rectangle,
        cursor_pos: iced::Point,
    ) {
        let cam = self.camera();
        // Arc-in-progress preview — a ring on each click. With 0 clicks:
        // nothing. 1 click: a dashed line to the cursor (start → current).
        if !self.arc_points.is_empty() {
            let accent = self.prefs.canvas_ink.amber;
            let cursor_world = cam.screen_to_world(cursor_pos, bounds);
            let (snap_x, snap_y) = if self.prefs.snap_enabled && self.prefs.snap_grid_mm > 0.0 {
                let g = self.prefs.snap_grid_mm;
                (
                    (cursor_world.x as f64 / g).round() * g,
                    (cursor_world.y as f64 / g).round() * g,
                )
            } else {
                (cursor_world.x as f64, cursor_world.y as f64)
            };
            let dashed = canvas::Stroke::default()
                .with_color(Color { a: 0.6, ..accent })
                .with_width(1.0);
            // Draw committed anchors.
            for p in &self.arc_points {
                let sp = cam.world_to_screen(iced::Point::new(p.x as f32, p.y as f32), bounds);
                let ring = canvas::Path::circle(sp, 4.0);
                frame.stroke(
                    &ring,
                    canvas::Stroke::default().with_color(accent).with_width(1.5),
                );
            }
            // With both anchors down the cursor is the third point and
            // `draw_shape_object_preview` draws the arc the click places.
            // With one, no arc is determined yet: a chord to the cursor.
            if let [start] = self.arc_points[..] {
                let p1 =
                    cam.world_to_screen(iced::Point::new(start.x as f32, start.y as f32), bounds);
                let p2 =
                    cam.world_to_screen(iced::Point::new(snap_x as f32, snap_y as f32), bounds);
                frame.stroke(&canvas::Path::line(p1, p2), dashed);
            }
        }
    }

    /// Lasso-in-progress preview.
    pub(in crate::canvas) fn draw_lasso_preview(
        &self,
        frame: &mut canvas::Frame,
        bounds: Rectangle,
        cursor_pos: iced::Point,
    ) {
        let cam = self.camera();
        // Lasso-in-progress preview — solid segments between
        // vertices plus a rubber-band dashed line from the
        // last vertex to the cursor. Same colour as the
        // selection accent so it reads as "selection in
        // progress".
        if let Some(lasso) = &self.lasso_polygon
            && !lasso.is_empty()
        {
            // Use the selection overlay colour so lasso
            // reads as "selection in progress" — same as
            // the box-select rubber-band.
            let accent = self.prefs.canvas_ink.lasso_blue;
            let stroke = canvas::Stroke::default().with_color(accent).with_width(1.5);
            // Segments between committed vertices.
            for pair in lasso.windows(2) {
                let p1 = cam
                    .world_to_screen(iced::Point::new(pair[0].x as f32, pair[0].y as f32), bounds);
                let p2 = cam
                    .world_to_screen(iced::Point::new(pair[1].x as f32, pair[1].y as f32), bounds);
                frame.stroke(&canvas::Path::line(p1, p2), stroke);
            }
            // Rubber-band from last vertex → cursor (snapped).
            if let Some(last) = lasso.last() {
                let cursor_world = cam.screen_to_world(cursor_pos, bounds);
                let (snap_x, snap_y) = if self.prefs.snap_enabled && self.prefs.snap_grid_mm > 0.0 {
                    let g = self.prefs.snap_grid_mm;
                    (
                        (cursor_world.x as f64 / g).round() * g,
                        (cursor_world.y as f64 / g).round() * g,
                    )
                } else {
                    (cursor_world.x as f64, cursor_world.y as f64)
                };
                let p1 =
                    cam.world_to_screen(iced::Point::new(last.x as f32, last.y as f32), bounds);
                let p2 =
                    cam.world_to_screen(iced::Point::new(snap_x as f32, snap_y as f32), bounds);
                let dashed = canvas::Stroke::default()
                    .with_color(Color { a: 0.6, ..accent })
                    .with_width(1.0);
                frame.stroke(&canvas::Path::line(p1, p2), dashed);
            }
            // Small circle at the first vertex to hint
            // "click here to close the polygon".
            if lasso.len() >= 3 {
                let first = lasso[0];
                let p =
                    cam.world_to_screen(iced::Point::new(first.x as f32, first.y as f32), bounds);
                let ring = canvas::Path::circle(p, 5.0);
                frame.stroke(
                    &ring,
                    canvas::Stroke::default().with_color(accent).with_width(1.5),
                );
            }
        }
    }

    /// The width the placed wire, bus or harness wire draws at, under the
    /// stroke law in this window's device-pixel grid.
    pub(crate) fn placed_wire_stroke_px(&self, scale: f32) -> f32 {
        let placed_mm = match self.prefs.current_tool {
            crate::app::Tool::Bus => self.prefs.schematic_defaults.bus_mm(),
            crate::app::Tool::HarnessWire => signex_types::schematic::SCHEMATIC_HARNESS_STROKE_MM,
            _ => self.prefs.schematic_defaults.wire_mm(0.0, None),
        };
        signex_types::schematic::stroke_px(
            placed_mm as f32,
            scale,
            self.prefs.device_px_per_logical_px,
        )
    }

    /// A placed-wire preview segment between screen points: the placed
    /// width and the whole-pixel snap, as the scene replay gives a wire.
    pub(crate) fn placed_wire_line(
        &self,
        from: iced::Point,
        to: iced::Point,
        scale: f32,
    ) -> (iced::Point, iced::Point, f32) {
        self.snap_screen_line(from, to, self.placed_wire_stroke_px(scale))
    }

    /// Wire-in-progress rubber-band, constrained by the active draw mode.
    pub(in crate::canvas) fn draw_wire_preview(
        &self,
        frame: &mut canvas::Frame,
        bounds: Rectangle,
        cursor_pos: iced::Point,
        hotspot: Option<signex_types::schematic::Point>,
    ) {
        let Some(strokes) = self.wire_preview_strokes(bounds, cursor_pos, hotspot) else {
            return;
        };
        for (p1, p2, stroke) in strokes.styled(self.placed_wire_color()) {
            frame.stroke(&canvas::Path::line(p1, p2), stroke);
        }
    }

    /// The colour the placed wire, bus or harness wire draws in when it
    /// carries no colour of its own: what the routing preview draws in.
    pub(crate) fn placed_wire_color(&self) -> Color {
        let colors = &self.prefs.canvas_colors;
        let color = match self.prefs.current_tool {
            crate::app::Tool::Bus => colors.bus,
            crate::app::Tool::HarnessWire => colors.harness_color(),
            _ => colors.wire,
        };
        crate::render_config::to_iced(&color)
    }

    /// Screen segments and widths of the wire-in-progress preview, snapped
    /// like a placed wire (#1888); `None` when no wire is being drawn.
    pub(crate) fn wire_preview_strokes(
        &self,
        bounds: Rectangle,
        cursor_pos: iced::Point,
        hotspot: Option<signex_types::schematic::Point>,
    ) -> Option<WirePreviewStrokes> {
        if !self.drawing_mode || self.wire_preview.is_empty() {
            return None;
        }
        let cam = self.camera();
        let to_screen = |p: &signex_types::schematic::Point| {
            cam.world_to_screen(iced::Point::new(p.x as f32, p.y as f32), bounds)
        };
        let mut strokes = WirePreviewStrokes::default();
        for pair in self.wire_preview.windows(2) {
            let line = self.placed_wire_line(to_screen(&pair[0]), to_screen(&pair[1]), cam.scale);
            strokes.placed.push(line);
        }
        // Rubber-band from last point to cursor (constrained by draw mode)
        if let Some(last) = self.wire_preview.last() {
            let cursor_world = cam.screen_to_world(cursor_pos, bounds);
            // Snap cursor to grid so the rubber-band preview matches what will be placed
            let (snap_x, snap_y) = if let Some(h) = hotspot {
                (h.x, h.y)
            } else if self.prefs.snap_enabled && self.prefs.snap_grid_mm > 0.0 {
                let g = self.prefs.snap_grid_mm;
                (
                    (cursor_world.x as f64 / g).round() * g,
                    (cursor_world.y as f64 / g).round() * g,
                )
            } else {
                (cursor_world.x as f64, cursor_world.y as f64)
            };
            let start = signex_types::schematic::Point::new(last.x, last.y);
            let end = signex_types::schematic::Point::new(snap_x, snap_y);

            // The same rule the click commits with (#2372).
            let segments = self.prefs.corner_rule.legs(start, end);

            for (p1, p2) in &segments {
                let line = self.placed_wire_line(to_screen(p1), to_screen(p2), cam.scale);
                strokes.rubber.push(line);
            }
        }
        Some(strokes)
    }
}

/// Screen-space segments of the wire preview: `(from, to, width)`, in
/// logical pixels.
#[derive(Default)]
pub(crate) struct WirePreviewStrokes {
    pub placed: Vec<(iced::Point, iced::Point, f32)>,
    pub rubber: Vec<(iced::Point, iced::Point, f32)>,
}

/// A preview segment's screen ends and the stroke it draws with.
pub(crate) type StyledSegment = (iced::Point, iced::Point, canvas::Stroke<'static>);

impl WirePreviewStrokes {
    /// Each segment with the stroke it draws with: the stroke of a placed
    /// wire or bus segment, so corners join the same; the rubber band at
    /// 70% opacity.
    pub(crate) fn styled(self, color: Color) -> Vec<StyledSegment> {
        let faded = Color { a: 0.7, ..color };
        let tinted = |colour: Color| {
            move |(a, b, w): (iced::Point, iced::Point, f32)| {
                (
                    a,
                    b,
                    crate::renderer_scene_canvas::solid_line_stroke(w, colour),
                )
            }
        };
        let placed = self.placed.into_iter().map(tinted(color));
        placed
            .chain(self.rubber.into_iter().map(tinted(faded)))
            .collect()
    }
}

use super::super::*;

/// Half the arm length of a connection-point X, in mm on the sheet: it grows
/// with the zoom like the pin it marks.
const CONNECTION_X_HALF_MM: f32 = 0.6;
/// The smallest half arm (px), so the X stays visible zoomed out.
const CONNECTION_X_HALF_MIN_PX: f32 = 6.0;
/// Stroke width of the X, in mm on the sheet, and its floor in px.
const CONNECTION_X_STROKE_MM: f32 = 0.12;
const CONNECTION_X_STROKE_MIN_PX: f32 = 1.5;

/// The half arm and stroke width (px) of a connection-point X at `scale`
/// (screen px per sheet mm).
fn connection_x_size(scale: f32) -> (f32, f32) {
    (
        (CONNECTION_X_HALF_MM * scale).max(CONNECTION_X_HALF_MIN_PX),
        (CONNECTION_X_STROKE_MM * scale).max(CONNECTION_X_STROKE_MIN_PX),
    )
}

/// Where the end a grip holds lands for `delta`, as the one marker of a grip
/// drag.
fn grip_mark(
    lifted: &signex_types::schematic::SchematicSheet,
    grip: super::super::wire_grip::WireGrip,
    delta: Option<(f64, f64)>,
) -> Vec<(f64, f64)> {
    let (Some(end), Some((dx, dy))) = (super::super::wire_grip::grip_end(lifted, grip), delta)
    else {
        return Vec::new();
    };
    vec![(end.x + dx, end.y + dy)]
}

impl SchematicCanvas<'_> {
    /// Drag-to-move guide line + connection-point X markers.
    pub(in crate::canvas) fn draw_move_guides(
        &self,
        frame: &mut canvas::Frame,
        state: &CanvasState,
        bounds: Rectangle,
    ) {
        let cam = self.camera();
        // Drag-to-move: the content layer already renders selected items
        // at the dragged offset (via shifted_snapshot). Here we just handle
        // the symbol-field anchor→moved guide line, which the content
        // render doesn't draw on its own.
        if state.move_dragging
            && !self.float_is_stale(state)
            && let (Some(origin), Some(current)) = (state.move_origin, state.move_current)
        {
            let dx = (current.0 - origin.0) as f32;
            let dy = (current.1 - origin.1) as f32;
            if let Some(render_cache) = self.active_render_cache()
                && let Some(preview) = render_cache.prepared_preview()
            {
                for sel in &self.selected {
                    use signex_types::schematic::SelectedKind;
                    if matches!(
                        sel.kind,
                        SelectedKind::SymbolRefField
                            | SelectedKind::SymbolValField
                            | SelectedKind::SymbolParamField
                    ) {
                        let (anchor_pos, moved_pos) = match sel.kind {
                            SelectedKind::SymbolRefField => (
                                preview.symbol_position(sel.uuid),
                                preview.symbol_reference_position(sel.uuid),
                            ),
                            SelectedKind::SymbolValField => (
                                preview.symbol_position(sel.uuid),
                                preview.symbol_value_position(sel.uuid),
                            ),
                            _ => {
                                preview
                                    .field_text_by_id(sel.uuid)
                                    .map_or((None, None), |(s, t)| {
                                        (
                                            Some((s.position.x, s.position.y)),
                                            Some((t.text.position.x, t.text.position.y)),
                                        )
                                    })
                            }
                        };

                        if let (Some((anchor_x, anchor_y)), Some((field_x, field_y))) =
                            (anchor_pos, moved_pos)
                        {
                            let anchor = cam.world_to_screen(
                                iced::Point::new(anchor_x as f32, anchor_y as f32),
                                bounds,
                            );
                            let moved = cam.world_to_screen(
                                iced::Point::new(field_x as f32 + dx, field_y as f32 + dy),
                                bounds,
                            );

                            let guide = canvas::Path::line(anchor, moved);
                            frame.stroke(
                                &guide,
                                canvas::Stroke::default()
                                    .with_color(self.prefs.canvas_ink.drag_anchor)
                                    .with_width(1.0),
                            );

                            let anchor_circle = canvas::Path::circle(anchor, 3.0);
                            frame.fill(&anchor_circle, self.prefs.canvas_ink.drag_anchor);
                        }
                    }
                }
            }

            // Altium-style connection-point markers: small thin X at every
            // pin / wire-end / junction position of the dragged objects.
            // The lifted items, not the sheet: the markers cost the selection,
            // not the sheet size, per frame (#1335).
            let layers = self.drag_layers.borrow();
            if let Some(snap) = layers.lifted() {
                let x_color = self.prefs.canvas_ink.drag_cross;
                let (r, width) = connection_x_size(cam.scale);
                let x_stroke = canvas::Stroke::default()
                    .with_color(x_color)
                    .with_width(width);
                let draw_x = |frame: &mut canvas::Frame, screen: iced::Point| {
                    frame.stroke(
                        &canvas::Path::line(
                            iced::Point::new(screen.x - r, screen.y - r),
                            iced::Point::new(screen.x + r, screen.y + r),
                        ),
                        x_stroke,
                    );
                    frame.stroke(
                        &canvas::Path::line(
                            iced::Point::new(screen.x - r, screen.y + r),
                            iced::Point::new(screen.x + r, screen.y - r),
                        ),
                        x_stroke,
                    );
                };
                let dragged = match state.held_grip() {
                    // A grip moves only the end it holds.
                    Some(grip) => grip_mark(snap, grip, self.drag_delta(state)),
                    None => {
                        let mut points = super::drag_points::dragged_connection_points(
                            snap,
                            &self.selected,
                            dx as f64,
                            dy as f64,
                        );
                        // A dragged wire carries its mid-span joins too (dots,
                        // sheet pins): each is a connection the drag keeps.
                        points.extend(
                            layers
                                .contacts()
                                .iter()
                                .map(|p| (p.x + dx as f64, p.y + dy as f64)),
                        );
                        points
                    }
                };
                for (wx, wy) in dragged {
                    let s = cam.world_to_screen(iced::Point::new(wx as f32, wy as f32), bounds);
                    draw_x(&mut *frame, s);
                }
            }
        }
    }

    /// Drag-to-select (box-select) rectangle.
    pub(in crate::canvas) fn draw_select_rect(
        &self,
        frame: &mut canvas::Frame,
        state: &CanvasState,
        bounds: Rectangle,
    ) {
        let cam = self.camera();
        // Drag-to-select rectangle
        if let (Some(start), Some(end)) = (state.select_drag_start, state.select_drag_end) {
            let s1 = cam.world_to_screen(iced::Point::new(start.0 as f32, start.1 as f32), bounds);
            let s2 = cam.world_to_screen(iced::Point::new(end.0 as f32, end.1 as f32), bounds);
            let x = s1.x.min(s2.x);
            let y = s1.y.min(s2.y);
            let w = (s2.x - s1.x).abs();
            let h = (s2.y - s1.y).abs();
            if w > 2.0 || h > 2.0 {
                // Fill (semi-transparent blue)
                frame.fill_rectangle(
                    iced::Point::new(x, y),
                    iced::Size::new(w, h),
                    self.prefs.canvas_ink.marquee_fill,
                );
                // Border (dashed blue)
                let rect_path =
                    canvas::Path::rectangle(iced::Point::new(x, y), iced::Size::new(w, h));
                frame.stroke(
                    &rect_path,
                    canvas::Stroke::default()
                        .with_color(self.prefs.canvas_ink.marquee_edge)
                        .with_width(1.0),
                );
            }
        }
    }
}

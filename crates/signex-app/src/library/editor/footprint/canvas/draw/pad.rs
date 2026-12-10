//! Pad rendering + Pads-mode multi-click gesture preview.

use iced::widget::canvas::{self, Path, Stroke};
use iced::{Color, Point, Radians, Vector};

use super::super::super::layers::LayerPalette;
use super::super::super::state::{EditorPad, FootprintEditorState, PadsTool, PlaceArcPending};
use super::super::FootprintCanvasState;
use super::graphite::board_ink;

/// When a pad carries its number.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum PadLabels {
    /// The editor: from `EDITOR_LABEL_SCALE` px/mm up.
    Editor,
    /// Previews: once the pad's smaller side is at least this many px.
    MinPadPx(f32),
}

const EDITOR_LABEL_SCALE: f32 = 25.0;

impl PadLabels {
    fn shows(self, scale: f32, size_mm: (f64, f64)) -> bool {
        match self {
            Self::Editor => scale >= EDITOR_LABEL_SCALE,
            Self::MinPadPx(px) => (size_mm.0.min(size_mm.1) as f32) * scale >= px,
        }
    }
}

/// A trapezoid pad's outline about `centre`, `scale` px per mm, from the
/// board's own corner rule (`signex_types::pcb_pad_shape`); `None` for a
/// delta that makes no copper (#2242).
pub(super) fn trapezoid_path(
    centre: Point,
    size_mm: (f64, f64),
    delta: [f64; 2],
    scale: f32,
) -> Option<Path> {
    use signex_types::pcb::Point as Mm;
    let corners = signex_types::pcb_pad_shape::trapezoid_corners(
        Mm::new(size_mm.0, size_mm.1),
        Mm::new(delta[0], delta[1]),
    )
    .ok()?;
    let at = |c: Mm| Point::new(centre.x + c.x as f32 * scale, centre.y + c.y as f32 * scale);
    Some(Path::new(|b| {
        b.move_to(at(corners[0]));
        corners[1..].iter().for_each(|c| b.line_to(at(*c)));
        b.close();
    }))
}

/// Render a single pad — copper outline and drilled hole. The number is
/// [`draw_pad_number`], drawn after all pads.
pub(super) fn draw_pad(
    frame: &mut canvas::Frame,
    cstate: &FootprintCanvasState,
    pad: &EditorPad,
    is_selected: bool,
    palette: LayerPalette,
) {
    use signex_library::PadShape as PS;
    let layer = pad.primary_layer();
    let color = layer.color();
    // Pad-local extents: the shape is built around the origin and the
    // whole path is placed by the saved transform below, so rotation
    // is applied once here rather than smeared through every vertex.
    let half_w = (pad.size_mm.0 as f32) * 0.5 * cstate.scale;
    let half_h = (pad.size_mm.1 as f32) * 0.5 * cstate.scale;
    let size = iced::Size::new(half_w * 2.0, half_h * 2.0);
    let p0 = Point::new(-half_w, -half_h);
    let centre = Point::ORIGIN;

    // v0.20 — branch on pad.shape to render the actual copper
    // outline. Round/Oval use a stretched circle; RoundRect uses
    // rect with arc corners; Chamfered uses a 6/8-vertex polygon;
    // Custom falls back to its provided polygon points.
    let shape_path = match &pad.shape {
        PS::Round | PS::Oval => Path::new(|b| {
            let segments = 36;
            for i in 0..=segments {
                let t = i as f32 / segments as f32 * std::f32::consts::TAU;
                let x = centre.x + half_w * t.cos();
                let y = centre.y + half_h * t.sin();
                if i == 0 {
                    b.move_to(Point::new(x, y));
                } else {
                    b.line_to(Point::new(x, y));
                }
            }
            b.close();
        }),
        PS::RoundRect { radius_ratio } => {
            let r = (half_w.min(half_h) * (*radius_ratio as f32 * 2.0)).max(0.5);
            Path::new(|b| {
                b.move_to(Point::new(centre.x - half_w + r, centre.y - half_h));
                b.line_to(Point::new(centre.x + half_w - r, centre.y - half_h));
                b.arc_to(
                    Point::new(centre.x + half_w, centre.y - half_h),
                    Point::new(centre.x + half_w, centre.y - half_h + r),
                    r,
                );
                b.line_to(Point::new(centre.x + half_w, centre.y + half_h - r));
                b.arc_to(
                    Point::new(centre.x + half_w, centre.y + half_h),
                    Point::new(centre.x + half_w - r, centre.y + half_h),
                    r,
                );
                b.line_to(Point::new(centre.x - half_w + r, centre.y + half_h));
                b.arc_to(
                    Point::new(centre.x - half_w, centre.y + half_h),
                    Point::new(centre.x - half_w, centre.y + half_h - r),
                    r,
                );
                b.line_to(Point::new(centre.x - half_w, centre.y - half_h + r));
                b.arc_to(
                    Point::new(centre.x - half_w, centre.y - half_h),
                    Point::new(centre.x - half_w + r, centre.y - half_h),
                    r,
                );
                b.close();
            })
        }
        PS::Chamfered {
            chamfer_ratio,
            corners,
        } => {
            let c = (half_w.min(half_h) * (*chamfer_ratio as f32 * 2.0)).max(0.5);
            Path::new(|b| {
                let tl = Point::new(centre.x - half_w, centre.y - half_h);
                let tr = Point::new(centre.x + half_w, centre.y - half_h);
                let br = Point::new(centre.x + half_w, centre.y + half_h);
                let bl = Point::new(centre.x - half_w, centre.y + half_h);

                b.move_to(Point::new(tl.x + c, tl.y));
                if corners.top_right {
                    b.line_to(Point::new(tr.x - c, tr.y));
                    b.line_to(Point::new(tr.x, tr.y + c));
                } else {
                    b.line_to(tr);
                }
                if corners.bottom_right {
                    b.line_to(Point::new(br.x, br.y - c));
                    b.line_to(Point::new(br.x - c, br.y));
                } else {
                    b.line_to(br);
                }
                if corners.bottom_left {
                    b.line_to(Point::new(bl.x + c, bl.y));
                    b.line_to(Point::new(bl.x, bl.y - c));
                } else {
                    b.line_to(bl);
                }
                if corners.top_left {
                    b.line_to(Point::new(tl.x, tl.y + c));
                    b.line_to(Point::new(tl.x + c, tl.y));
                } else {
                    b.line_to(tl);
                    b.line_to(Point::new(tl.x + c, tl.y));
                }
                b.close();
            })
        }
        PS::Trapezoid { delta } => trapezoid_path(centre, pad.size_mm, *delta, cstate.scale)
            .unwrap_or_else(|| Path::rectangle(p0, size)),
        PS::Custom(poly) => Path::new(|b| {
            // Polygon points are already pad-local offsets in mm; scale
            // them into the local pixel frame the transform places.
            let local = |pt: &[f64; 2]| {
                Point::new(pt[0] as f32 * cstate.scale, pt[1] as f32 * cstate.scale)
            };
            if let Some((first, rest)) = poly.points.split_first() {
                b.move_to(local(first));
                for pt in rest {
                    b.line_to(local(pt));
                }
                b.close();
            }
        }),
        _ => Path::rectangle(p0, size),
    };

    let outline_color = if is_selected {
        palette.selection_ink()
    } else {
        palette.pad_edge(color)
    };
    // Place the whole copper shape with one saved transform. World and
    // screen share a handedness here — `world_to_screen` applies no Y
    // flip — so the screen rotation takes the world sign unnegated.
    let screen_centre = cstate.world_to_screen(pad.position_mm);
    frame.with_save(|inner| {
        inner.translate(Vector::new(screen_centre.x, screen_centre.y));
        inner.rotate(Radians(pad.rotation_deg.to_radians() as f32));
        inner.fill(
            &shape_path,
            Color {
                a: palette.pad_fill_alpha(),
                ..color
            },
        );
        inner.stroke(&shape_path, pad_outline(is_selected, outline_color));

        // Through-hole / NPT pads carry a positive `drill_diameter_mm`:
        // a round drill or a slot, drawn as a black "punched" opening on
        // top of the copper, inside the transform so it rides the pad.
        super::pad_hole::draw_pad_hole(inner, pad, cstate.scale, is_selected);
    });
}

/// The dash of a selected pad's outline, the footprint canvas's other
/// dashes' pattern.
const SELECTED_DASH: [f32; 2] = [5.0, 3.0];

/// The outline a pad is stroked with: thin and solid in its edge colour, or
/// thicker and dashed in the selection ink when selected (#2262).
fn pad_outline(is_selected: bool, color: Color) -> Stroke<'static> {
    let solid = Stroke::default()
        .with_width(if is_selected { 1.6 } else { 0.8 })
        .with_color(color);
    if !is_selected {
        return solid;
    }
    Stroke {
        line_dash: canvas::LineDash {
            segments: &SELECTED_DASH,
            offset: 0,
        },
        ..solid
    }
}

/// A pad's number, drawn outside the pad's saved transform so it stays
/// upright at every rotation. Callers draw every pad first and the numbers
/// after (a Frame draws in call order, fork #18), so a neighbouring pad never
/// covers a number.
pub(super) fn draw_pad_number(
    frame: &mut canvas::Frame,
    cstate: &FootprintCanvasState,
    pad: &EditorPad,
    labels: PadLabels,
) {
    if labels.shows(cstate.scale, pad.size_mm) && !pad.number.is_empty() {
        let centre = cstate.world_to_screen(pad.position_mm);
        let text_size = (cstate.scale * 0.35).clamp(8.0, 16.0);
        frame.fill_text(canvas::Text {
            content: pad.number.clone(),
            position: Point::new(centre.x, centre.y - text_size / 2.0),
            size: text_size.into(),
            color: board_ink().pad_number,
            align_x: iced::alignment::Horizontal::Center.into(),
            align_y: iced::alignment::Vertical::Top,
            ..canvas::Text::default()
        });
    }
}

/// v0.18.16 — Pads-mode multi-click gesture preview. Reads the
/// in-flight tool state (`track_first` / `place_arc_pending` /
/// `place_polygon_vertices`) plus `cursor_mm` and draws a ghost
/// preview of what the next click will commit.
pub(in crate::library::editor::footprint::canvas) fn draw_pads_tool_preview(
    frame: &mut canvas::Frame,
    cstate: &FootprintCanvasState,
    state: &FootprintEditorState,
) {
    let Some(cursor) = state.cursor_mm else {
        return;
    };
    let ghost_colour = board_ink().pad_tool_ghost;
    let stroke_px = 1.2_f32;
    let stroke = || {
        Stroke::default()
            .with_width(stroke_px)
            .with_color(ghost_colour)
    };

    match state.pads_tool {
        PadsTool::PlaceTrack => {
            if let Some((sx, sy)) = state.track_first {
                let p0 = cstate.world_to_screen((sx, sy));
                let p1 = cstate.world_to_screen(cursor);
                frame.stroke(&Path::line(p0, p1), stroke());
                let dot = Path::circle(p0, 3.0);
                frame.fill(&dot, ghost_colour);
            }
        }
        PadsTool::PlaceArc => match state.place_arc_pending {
            PlaceArcPending::Idle => {}
            PlaceArcPending::Center { center: (cx, cy) } => {
                let c = cstate.world_to_screen((cx, cy));
                let cur = cstate.world_to_screen(cursor);
                frame.stroke(&Path::line(c, cur), stroke());
                frame.fill(&Path::circle(c, 3.0), ghost_colour);
            }
            PlaceArcPending::Start {
                center: (cx, cy),
                start: (sx, sy),
            } => {
                let c = cstate.world_to_screen((cx, cy));
                let radius_world = ((sx - cx).powi(2) + (sy - cy).powi(2)).sqrt();
                let r_px = (radius_world as f32) * cstate.scale;
                let start_rad = ((sy - cy).atan2(sx - cx)) as f32;
                let end_rad = ((cursor.1 - cy).atan2(cursor.0 - cx)) as f32;
                let sweep = end_rad - start_rad;
                let segments = 64;
                let path = Path::new(|builder| {
                    let p0_x = c.x + r_px * start_rad.cos();
                    let p0_y = c.y + r_px * start_rad.sin();
                    builder.move_to(Point::new(p0_x, p0_y));
                    for i in 1..=segments {
                        let t = (i as f32) / (segments as f32);
                        let a = start_rad + sweep * t;
                        let p_x = c.x + r_px * a.cos();
                        let p_y = c.y + r_px * a.sin();
                        builder.line_to(Point::new(p_x, p_y));
                    }
                });
                frame.stroke(&path, stroke());
                frame.fill(&Path::circle(c, 3.0), ghost_colour);
            }
        },
        // v0.14 — Place Text Frame press-drag-release ghost (item
        // ③). Reads the live `cstate.drag` anchor (set on press for
        // any empty-canvas click) rather than a `state` pending
        // field, since the gesture commits in one message on
        // release — there's no cross-click state to persist.
        PadsTool::PlaceTextFrame => {
            if let Some(drag) = cstate.drag
                && drag.pad_idx == usize::MAX
            {
                let p0 = cstate.world_to_screen(drag.grab_offset_mm);
                let p1 = cstate.world_to_screen(cursor);
                let rect = Path::rectangle(
                    Point::new(p0.x.min(p1.x), p0.y.min(p1.y)),
                    iced::Size::new((p1.x - p0.x).abs(), (p1.y - p0.y).abs()),
                );
                frame.stroke(&rect, stroke());
                frame.fill(&Path::circle(p0, 3.0), ghost_colour);
            }
        }
        PadsTool::PlacePolygon | PadsTool::PlaceRegion => {
            let verts = &state.place_polygon_vertices;
            if verts.is_empty() {
                return;
            }
            let path = Path::new(|builder| {
                let first = cstate.world_to_screen(verts[0]);
                builder.move_to(first);
                for v in verts.iter().skip(1) {
                    builder.line_to(cstate.world_to_screen(*v));
                }
                let cur = cstate.world_to_screen(cursor);
                builder.line_to(cur);
                if verts.len() >= 2 {
                    builder.line_to(first);
                }
            });
            frame.stroke(&path, stroke());
            for v in verts {
                let p = cstate.world_to_screen(*v);
                frame.fill(&Path::circle(p, 3.0), ghost_colour);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #2262: a selected pad is outlined dashed, so the selection reads
    /// apart from the pad's own edge; an unselected pad keeps a solid edge.
    #[test]
    fn a_selected_pad_is_outlined_dashed_and_an_unselected_one_solid() {
        let selected = pad_outline(true, Color::WHITE);
        assert!(
            !selected.line_dash.segments.is_empty(),
            "the selected pad's outline is dashed"
        );
        assert_eq!(selected.width, 1.6, "the selected outline keeps its width");
        let plain = pad_outline(false, Color::WHITE);
        assert!(
            plain.line_dash.segments.is_empty(),
            "an unselected pad's edge is solid"
        );
    }
}

//! Lowers sheet drawings to the scene's ordered bucket (#1579).
//!
//! Every drawing becomes one or more [`OrderedItem`]s pushed in file order, so
//! the order on the sheet is the paint order on both the CPU replay and the
//! GPU. A circle is a fill disc (only when filled) then a ring: separate fill
//! and stroke colours, and the ring's SDF reads the stroke at the centre even
//! when it is wider than the radius.

use super::snapshot::arc_geometry;
use super::*;
use signex_gfx::primitive::arc::Arc;
use signex_gfx::primitive::circle::Circle;
use signex_gfx::primitive::line::LineSegment;
use signex_gfx::primitive::ordered::OrderedItem;
use signex_gfx::primitive::polygon::GpuPolygon;

const CLEAR: [f32; 4] = [0.0, 0.0, 0.0, 0.0];

/// How a drawing is stroked and filled, resolved from the document.
struct Look {
    stroke: [f32; 4],
    fill: [f32; 4],
    width_mm: f32,
}

fn solid_line(p0: Point, p1: Point, look: &Look) -> OrderedItem {
    OrderedItem::Line(LineSegment {
        p0: [p0.x as f32, p0.y as f32],
        p1: [p1.x as f32, p1.y as f32],
        width: look.width_mm,
        color: look.stroke,
        style: 0,
        _pad: 0,
    })
}

fn polygon(vertices: Vec<[f32; 2]>, look: &Look) -> OrderedItem {
    OrderedItem::Polygon(GpuPolygon {
        holes: Vec::new(),
        vertices,
        fill_color: look.fill,
        stroke_color: Some(look.stroke),
        stroke_width: look.width_mm,
    })
}

/// Append `drawing`'s items to `out`. `scale` is the screen scale, for the
/// radius floors.
pub(super) fn push_drawing(
    drawing: &SchDrawing,
    colors: &CanvasColors,
    focus_set: Option<&FocusSet>,
    scale: f32,
    defaults: &signex_types::schematic::SchematicDefaults,
    out: &mut Vec<OrderedItem>,
) {
    let (uuid, width, fill, stroke_color) = match drawing {
        SchDrawing::Curve(c) => (c.uuid, c.width, c.drawn_fill(), &c.stroke_color),
        SchDrawing::Bezier(b) => {
            let base = focus_color(to_iced(&colors.body), focus_set, b.uuid);
            return super::bezier::push_bezier(b, base, defaults, out);
        }
        SchDrawing::Dimension(d) => {
            let base = focus_color(to_iced(&colors.body), focus_set, d.uuid);
            return super::dimension::push_dimension(d, base, defaults, out);
        }
        SchDrawing::Table(t) => {
            let base = focus_color(to_iced(&colors.body), focus_set, t.uuid);
            return super::sch_table::push_table(t, base, colors, defaults, out);
        }
        // #1116: the scene draws an image's border line; its picture is the
        // canvas's image layer (`canvas/draw/images.rs`).
        SchDrawing::Image(i) => {
            if i.border {
                // Its own colour and width where it set them (#4423).
                let ink = i.border_color.as_ref().map_or(&colors.body, |c| c);
                let base = focus_color(to_iced(ink), focus_set, i.uuid);
                let width_mm = i.border_width_or(defaults.shape_stroke_mm(0.0));
                out.push(box_outline(i.bounds(), base, width_mm));
            }
            return;
        }
        // #3522: not in the content scene. The canvas draws it on a layer
        // above the circuit (`canvas/draw/timing.rs`), whatever its place in
        // the drawing list.
        SchDrawing::TimingDiagram(_) => return,
        SchDrawing::Line {
            uuid,
            width,
            stroke_color,
            ..
        }
        | SchDrawing::Arc {
            uuid,
            width,
            stroke_color,
            ..
        } => (*uuid, *width, FillType::None, stroke_color),
        SchDrawing::Rect {
            uuid,
            width,
            fill,
            stroke_color,
            ..
        }
        | SchDrawing::Circle {
            uuid,
            width,
            fill,
            stroke_color,
            ..
        }
        | SchDrawing::Polyline {
            uuid,
            width,
            fill,
            stroke_color,
            ..
        } => (*uuid, *width, *fill, stroke_color),
    };
    let base_color = focus_color(to_iced(&colors.body), focus_set, uuid);
    let look = Look {
        stroke: to_rgba(resolve_stroke_color(stroke_color, base_color)),
        fill: fill_color_for(fill, stroke_color, colors)
            .map(to_rgba)
            .unwrap_or(CLEAR),
        width_mm: defaults.shape_stroke_mm(width) as f32,
    };

    match drawing {
        SchDrawing::Line { start, end, .. } => out.push(solid_line(*start, *end, &look)),
        SchDrawing::Rect { start, end, .. } => out.push(polygon(
            vec![
                [start.x as f32, start.y as f32],
                [end.x as f32, start.y as f32],
                [end.x as f32, end.y as f32],
                [start.x as f32, end.y as f32],
            ],
            &look,
        )),
        SchDrawing::Circle { center, radius, .. } => {
            push_circle(*center, *radius, &look, fill, scale, out);
        }
        SchDrawing::Arc {
            start, mid, end, ..
        } => push_arc_items([*start, *mid, *end], &look, scale, out),
        SchDrawing::Polyline { points, .. } => push_polyline(points, &look, fill, out),
        // #1267: a closed curve is one polygon (filled or not), an arc its
        // segments, from the shared outline the export draws too.
        SchDrawing::Curve(c) => {
            let outline = c.flatten();
            if c.shape.is_closed() {
                out.push(polygon(
                    outline.iter().map(|p| [p.x as f32, p.y as f32]).collect(),
                    &look,
                ));
            } else {
                out.extend(outline.windows(2).map(|w| solid_line(w[0], w[1], &look)));
            }
        }
        // Returned early above.
        SchDrawing::Bezier(_)
        | SchDrawing::Dimension(_)
        | SchDrawing::Table(_)
        | SchDrawing::Image(_)
        | SchDrawing::TimingDiagram(_) => {}
    }
}

/// The unfilled outline of the box `(lo, hi)` in `color`, `width_mm` wide:
/// an image's border.
fn box_outline((lo, hi): (Point, Point), color: Color, width_mm: f64) -> OrderedItem {
    let look = Look {
        stroke: to_rgba(color),
        fill: CLEAR,
        width_mm: width_mm as f32,
    };
    let corners = [(lo.x, lo.y), (hi.x, lo.y), (hi.x, hi.y), (lo.x, hi.y)];
    polygon(
        corners.iter().map(|&(x, y)| [x as f32, y as f32]).collect(),
        &look,
    )
}

/// The texts a drawing writes on the sheet (a dimension's value, a
/// table's cells); none for the classic shapes. `power_nets` colours a
/// table's power-net cells.
pub(super) fn push_drawing_texts(
    drawing: &SchDrawing,
    colors: &CanvasColors,
    focus_set: Option<&FocusSet>,
    power_nets: &std::collections::BTreeSet<String>,
    out: &mut Vec<TextInput>,
) {
    match drawing {
        SchDrawing::Dimension(d) => {
            let base = focus_color(to_iced(&colors.body), focus_set, d.uuid);
            out.push(super::dimension::label_text(d, base));
        }
        SchDrawing::Table(t) => {
            let ink = focus_color(to_iced(&colors.value), focus_set, t.uuid);
            let power = focus_color(to_iced(&colors.power), focus_set, t.uuid);
            super::sch_table::push_cell_texts(t, ink, power, power_nets, out);
        }
        SchDrawing::Line { .. }
        | SchDrawing::Rect { .. }
        | SchDrawing::Circle { .. }
        | SchDrawing::Arc { .. }
        | SchDrawing::Polyline { .. }
        | SchDrawing::Bezier(_)
        | SchDrawing::Image(_)
        | SchDrawing::Curve(_)
        | SchDrawing::TimingDiagram(_) => {}
    }
}

/// The power-net names a sheet's tables colour, read only when the sheet
/// has a table.
pub(super) fn power_nets_if_tables(sheet: &SchematicSheet) -> std::collections::BTreeSet<String> {
    if sheet
        .drawings
        .iter()
        .any(|d| matches!(d, SchDrawing::Table(_)))
    {
        signex_types::schematic::power_net_names(sheet)
    } else {
        Default::default()
    }
}

/// The box of a Bezier, dimension, table, image or curve; empty at the origin for
/// the classic shapes (their box is `drawing_aabb`'s own arms).
pub(crate) fn annotation_aabb(drawing: &SchDrawing) -> Aabb {
    let points = match drawing {
        SchDrawing::Bezier(b) => b.flatten(),
        SchDrawing::Curve(c) => c.flatten(),
        SchDrawing::Dimension(d) => d.outline_points(),
        SchDrawing::Table(t) => {
            let (lo, hi) = t.bounds();
            vec![lo, hi]
        }
        SchDrawing::Image(i) => {
            let (lo, hi) = i.bounds();
            vec![lo, hi]
        }
        SchDrawing::TimingDiagram(t) => {
            let (lo, hi) = t.bounds();
            vec![lo, hi]
        }
        SchDrawing::Line { .. }
        | SchDrawing::Rect { .. }
        | SchDrawing::Circle { .. }
        | SchDrawing::Arc { .. }
        | SchDrawing::Polyline { .. } => Vec::new(),
    };
    let mut iter = points.into_iter();
    let Some(first) = iter.next() else {
        return Aabb::new(0.0, 0.0, 0.0, 0.0);
    };
    iter.fold(Aabb::new(first.x, first.y, first.x, first.y), |b, p| {
        b.union(&Aabb::new(p.x, p.y, p.x, p.y))
    })
}

/// A solid or patterned segment in `color`.
pub(super) fn styled_line(
    p0: Point,
    p1: Point,
    width_mm: f32,
    color: [f32; 4],
    style: u32,
) -> OrderedItem {
    OrderedItem::Line(LineSegment {
        p0: [p0.x as f32, p0.y as f32],
        p1: [p1.x as f32, p1.y as f32],
        width: width_mm,
        color,
        style,
        _pad: 0,
    })
}

/// A filled triangle (an arrowhead) in `color`.
pub(super) fn filled_triangle(points: &[Point; 3], color: [f32; 4]) -> OrderedItem {
    OrderedItem::Polygon(GpuPolygon {
        holes: Vec::new(),
        vertices: points.iter().map(|p| [p.x as f32, p.y as f32]).collect(),
        fill_color: color,
        stroke_color: None,
        stroke_width: 0.0,
    })
}

fn push_circle(
    center: Point,
    radius: f64,
    look: &Look,
    fill: FillType,
    scale: f32,
    out: &mut Vec<OrderedItem>,
) {
    let radius = radius.max(screen_px_to_world_mm(
        signex_types::schematic::SCHEMATIC_RENDER_DRAWING_MIN_CIRCLE_RADIUS_PX,
        scale,
    )) as f32;
    let center = [center.x as f32, center.y as f32];
    if !matches!(fill, FillType::None) {
        out.push(OrderedItem::Circle(Circle {
            center,
            radius,
            stroke_width: 0.0,
            color: look.fill,
        }));
    }
    out.push(OrderedItem::Circle(Circle {
        center,
        radius,
        stroke_width: look.width_mm,
        color: look.stroke,
    }));
}

/// An arc, or the two straight segments a collinear triple degenerates to.
fn push_arc_items(points: [Point; 3], look: &Look, scale: f32, out: &mut Vec<OrderedItem>) {
    let [start, mid, end] = points;
    let Some(geometry) = arc_geometry(points, scale) else {
        out.push(solid_line(start, mid, look));
        out.push(solid_line(mid, end, look));
        return;
    };
    out.push(OrderedItem::Arc(Arc {
        center: geometry.center,
        radius: geometry.radius_mm,
        start_angle: geometry.start_angle_rad,
        end_angle: geometry.end_angle_rad,
        width: look.width_mm,
        color: look.stroke,
        _pad: [0.0; 3],
    }));
}

/// An unfilled polyline is its segments; a filled one is a polygon.
fn push_polyline(points: &[Point], look: &Look, fill: FillType, out: &mut Vec<OrderedItem>) {
    if points.len() < 2 {
        return;
    }
    if matches!(fill, FillType::None) {
        out.extend(
            points
                .windows(2)
                .map(|pair| solid_line(pair[0], pair[1], look)),
        );
    } else {
        out.push(polygon(
            points.iter().map(|p| [p.x as f32, p.y as f32]).collect(),
            look,
        ));
    }
}

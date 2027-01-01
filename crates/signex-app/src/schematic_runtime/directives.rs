//! How the sheet's directives are drawn and hit (#2420, #1281, #1489, #3397):
//! a Net Blanket is a dashed outline unless it has its own line style,
//! colour or see-through fill (#4423), a Compile Mask a dotted one; a Net
//! Parameters directive, a Differential Pair and a Net Blanket's class label
//! draw in their own Display style (Box, Tag or Glyph only), lowered once in
//! `signex_types::schematic::directive_drawing` so the exports draw the same
//! marks. All use the directive colour the No-ERC diamond uses
//! (`no_connect`). Design note: `docs/SCHEMATIC_DIRECTIVES.md`.

use super::*;
use signex_types::schematic::{DirectiveDrawing, SchDirective};

/// The outline stroke of a directive region, as thin as the No-ERC diamond.
const OUTLINE_MM: f32 = signex_types::schematic::SCHEMATIC_NO_CONNECT_STROKE_MM as f32;

/// How close a click must come to a region's edge to pick the directive, so
/// a click inside the region still reaches what it covers.
const EDGE_HIT_MM: f64 = 0.5;

// The flag's lines and box are shared with the exports (`signex-types`,
// `directive_flag`), so the canvas and the paper draw one flag.
use signex_types::schematic::DIRECTIVE_FLAG_TEXT_MM;
#[cfg(test)]
pub(super) use signex_types::schematic::directive_flag as flag;

/// The nets the directives sit on, by uuid, for a pair's Tag
/// (`signex_net::pair_tag_nets`); empty when no pair is drawn as a Tag.
/// Worked out once per revision ([`super::SchematicRenderCache`]).
pub type DirectiveNets = std::collections::HashMap<uuid::Uuid, String>;

/// What `push` appends the directives to.
pub(super) struct DirectiveOut<'a> {
    pub(super) wires: &'a mut Vec<WireInput>,
    pub(super) line_styles: &'a mut HashMap<u64, NetLineStyle>,
    /// Drawn under the symbols and wires: a Net Blanket's see-through fill
    /// (#4423).
    pub(super) polygons: &'a mut Vec<PolygonInput>,
    /// Drawn after the wires (`Scene::top_polygons`), so a plate covers
    /// the wire it sits on.
    pub(super) top_polygons: &'a mut Vec<PolygonInput>,
    pub(super) texts: &'a mut Vec<TextInput>,
}

/// How much the coupled-pair glyph grows so it stays readable when zoomed
/// out, as the No-ERC diamond does.
fn glyph_scale(scale: f32) -> f64 {
    let half = signex_types::schematic::SCHEMATIC_RENDER_NO_CONNECT_HALF_LEN_MM;
    let min = screen_px_to_world_mm(
        signex_types::schematic::SCHEMATIC_RENDER_NO_CONNECT_MIN_HALF_LEN_PX,
        scale,
    );
    (min / half).max(1.0)
}

/// The marks of `directive` beside its region outline, at `scale`.
pub(super) fn drawing(
    directive: &SchDirective,
    nets: Option<&DirectiveNets>,
    scale: f32,
) -> DirectiveDrawing {
    let net = net_of(directive, nets);
    signex_types::schematic::directive_drawing(directive, net, glyph_scale(scale))
}

/// The net `directive` sits on, when `nets` names one.
fn net_of<'a>(directive: &SchDirective, nets: Option<&'a DirectiveNets>) -> Option<&'a str> {
    nets.and_then(|nets| nets.get(&directive.uuid()))
        .map(String::as_str)
}

/// Append every directive in view to `out`: region outlines with their dash
/// as wires, a Box or a glyph as solid wires, and a Tag's pill or a Glyph
/// only square as a paper-filled top polygon with its glyph on top (top
/// polygons are drawn after the wires, so the plate covers the wire under
/// it, as on paper).
pub(super) fn push(
    snapshot: &SchematicRenderSnapshot,
    transform: &ScreenTransform,
    colors: &CanvasColors,
    bounds: Rectangle,
    focus_set: Option<&FocusSet>,
    nets: Option<&DirectiveNets>,
    out: DirectiveOut<'_>,
) {
    let paper = to_rgba(to_iced(&colors.paper));
    let family = resolve_family(None, snapshot.font_family.as_deref());
    for directive in &snapshot.directives {
        let marks = drawing(directive, nets, transform.scale);
        // Its own colour, else the theme's directive colour (#4358).
        let ink = marks.color.as_ref().unwrap_or(&colors.no_connect);
        let color = to_rgba(focus_color(to_iced(ink), focus_set, directive.uuid()));
        let base = renderer_id(directive.uuid());
        let mut segments: Vec<(Point, Point)> = directive
            .region()
            .map(|r| edges(&r).to_vec())
            .unwrap_or_default();
        let outline = segments.len();
        let plated = !marks.plates.is_empty();
        if !plated {
            segments.extend(marks.strokes.iter().copied());
        }
        let style = directive.region_line_style();
        if let (Some(fill), Some(r)) = (directive.region_fill_shown(), directive.region()) {
            let fill = to_rgba(focus_color(to_iced(&fill), focus_set, directive.uuid()));
            out.polygons.push(PolygonInput {
                vertices: [
                    [r.min_x, r.min_y],
                    [r.max_x, r.min_y],
                    [r.max_x, r.max_y],
                    [r.min_x, r.max_y],
                ]
                .map(|[x, y]| [x as f32, y as f32])
                .to_vec(),
                fill_color: fill,
                stroke_color: None,
                stroke_width_mm: 0.0,
            });
        }
        for (i, (p0, p1)) in segments.into_iter().enumerate() {
            let s0 = transform.world_to_screen((p0.x, p0.y));
            let s1 = transform.world_to_screen((p1.x, p1.y));
            if !line_visible(s0, s1, bounds) {
                continue;
            }
            let id = base.saturating_add(i as u64);
            out.wires.push(WireInput {
                id,
                p0: [p0.x as f32, p0.y as f32],
                p1: [p1.x as f32, p1.y as f32],
                width_mm: OUTLINE_MM,
                explicit_color: Some(color),
            });
            // The region's own edges take its dash; the rest is solid.
            if i < outline {
                out.line_styles.insert(id, style);
            }
        }
        let Some(area) = marks.bounds() else {
            continue;
        };
        let min = transform.world_to_screen((area.min_x, area.min_y));
        let max = transform.world_to_screen((area.max_x, area.max_y));
        let rect_min = iced::Point::new(min.x.min(max.x), min.y.min(max.y));
        let size = iced::Size::new((max.x - min.x).abs(), (max.y - min.y).abs());
        if !rect_visible(rect_min, size, bounds) {
            continue;
        }
        if plated {
            for plate in &marks.plates {
                out.top_polygons.push(PolygonInput {
                    vertices: plate.iter().map(|p| [p.x as f32, p.y as f32]).collect(),
                    fill_color: paper,
                    stroke_color: Some(color),
                    stroke_width_mm: OUTLINE_MM,
                });
            }
            for (a, b) in &marks.strokes {
                out.top_polygons.push(PolygonInput {
                    vertices: stroke_quad(*a, *b, f64::from(OUTLINE_MM)),
                    fill_color: color,
                    stroke_color: None,
                    stroke_width_mm: 0.0,
                });
            }
        }
        for line in marks.texts {
            out.texts.push(TextInput {
                content: line.text,
                position: [line.origin.x as f32, line.origin.y as f32],
                size_mm: DIRECTIVE_FLAG_TEXT_MM as f32,
                color,
                bold: line.bold,
                italic: false,
                family: family.clone(),
                rotation_rad: 0.0,
                h_align: HAlign::Left,
                v_align: VAlign::Top,
            });
        }
    }
}

/// Pieces of the disc a junction dot is redrawn with over a plate.
const DOT_STEPS: usize = 16;

/// Redraw over the plates in `top_polygons` every dot of `junctions` one
/// touches, so a stem's junction dot (DECISIONS 2026-11-21) is never painted
/// over by a Tag or a Glyph only square: junctions are drawn with the
/// circles, before the top polygons. Call it once both are built.
pub(super) fn push_dots_over_plates(
    junctions: &[JunctionInput],
    top_polygons: &mut Vec<PolygonInput>,
) {
    let plates: Vec<Aabb> = (top_polygons.iter())
        .filter_map(|polygon| polygon_bounds(&polygon.vertices))
        .collect();
    if plates.is_empty() {
        return;
    }
    for dot in junctions {
        let (cx, cy, r) = (
            f64::from(dot.center[0]),
            f64::from(dot.center[1]),
            f64::from(dot.radius_mm),
        );
        let disc = Aabb::new(cx - r, cy - r, cx + r, cy + r);
        if !plates.iter().any(|plate| plate.intersects(&disc)) {
            continue;
        }
        let vertices = (0..DOT_STEPS)
            .map(|i| {
                let a = std::f64::consts::TAU * i as f64 / DOT_STEPS as f64;
                [(cx + r * a.cos()) as f32, (cy + r * a.sin()) as f32]
            })
            .collect();
        top_polygons.push(PolygonInput {
            vertices,
            fill_color: dot.color,
            stroke_color: None,
            stroke_width_mm: 0.0,
        });
    }
}

/// The box around `vertices`; `None` when there are none.
fn polygon_bounds(vertices: &[[f32; 2]]) -> Option<Aabb> {
    let mut points = (vertices.iter()).map(|v| (f64::from(v[0]), f64::from(v[1])));
    let (x, y) = points.next()?;
    Some(points.fold(Aabb::new(x, y, x, y), |b, (x, y)| {
        b.union(&Aabb::new(x, y, x, y))
    }))
}

/// The segment `a`-`b` as a filled quad `width` mm wide, so a glyph drawn
/// on a plate stays on top of it.
fn stroke_quad(a: Point, b: Point, width: f64) -> Vec<[f32; 2]> {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len = dx.hypot(dy).max(f64::EPSILON);
    let (nx, ny) = (-dy / len * width * 0.5, dx / len * width * 0.5);
    [
        (a.x + nx, a.y + ny),
        (b.x + nx, b.y + ny),
        (b.x - nx, b.y - ny),
        (a.x - nx, a.y - ny),
    ]
    .map(|(x, y)| [x as f32, y as f32])
    .to_vec()
}

/// The four edges of `r`.
fn edges(r: &Aabb) -> [(Point, Point); 4] {
    let corners = [
        Point::new(r.min_x, r.min_y),
        Point::new(r.max_x, r.min_y),
        Point::new(r.max_x, r.max_y),
        Point::new(r.min_x, r.max_y),
    ];
    [0, 1, 2, 3].map(|i| (corners[i], corners[(i + 1) % 4]))
}

/// The segments `directive` is drawn with, in world mm: a region's four
/// edges first, then the strokes of its Display style (a Box's stem and
/// box, the coupled-pair glyph, a Tag's or a square's kind glyph). `scale`
/// keeps the pair glyph readable when zoomed out.
#[cfg(test)]
pub(super) fn strokes(directive: &SchDirective, scale: f32) -> Vec<(Point, Point)> {
    let mut out: Vec<(Point, Point)> = directive
        .region()
        .map(|r| edges(&r).to_vec())
        .unwrap_or_default();
    out.extend(drawing(directive, None, scale).strokes);
    out
}

/// The box a point directive is picked by: its mark grown by `margin` on
/// every side, with everything its Display style draws, a pair's Tag named
/// from `nets` as the canvas draws it.
fn point_area(directive: &SchDirective, nets: Option<&DirectiveNets>, margin: f64) -> Aabb {
    let at = directive.anchor();
    let mark = Aabb::new(at.x - margin, at.y - margin, at.x + margin, at.y + margin);
    let marks = signex_types::schematic::directive_drawing(directive, net_of(directive, nets), 1.0);
    marks.bounds().map_or(mark, |b| mark.union(&b))
}

/// The box of each directive for selection: a region's own box, a point
/// directive's small square with its marks. Pushed after every other item,
/// like the No-ERC diamond, so a mark on a wire wins the click; a region is
/// hit only near its edge ([`hit`]), so a click inside it still reaches what
/// it covers.
pub(super) fn push_item_bounds(
    snapshot: &SchematicRenderSnapshot,
    nets: Option<&DirectiveNets>,
    out: &mut Vec<ItemBound>,
) {
    for directive in &snapshot.directives {
        let anchor = directive.anchor();
        let bbox = (directive.region()).unwrap_or_else(|| point_area(directive, nets, 0.5));
        out.push(ItemBound {
            item: SelectedItem::new(directive.uuid(), SelectedKind::Directive),
            bbox,
            anchor,
        });
    }
}

/// Where a click picks the directive `id`: the area, and for a region the
/// hole inside it that is left to what the region covers. `None` when the
/// sheet has no such directive. The one rule `hit` and the hover index share;
/// `nets` sizes a pair's Tag on the text the canvas draws.
pub(super) fn pick_area(
    snapshot: &SchematicRenderSnapshot,
    nets: Option<&DirectiveNets>,
    id: uuid::Uuid,
) -> Option<(Aabb, Option<Aabb>)> {
    let directive = snapshot.directives.iter().find(|d| d.uuid() == id)?;
    Some(match directive.region() {
        Some(r) => {
            let inner = r.expand(-EDGE_HIT_MM);
            let hole = (inner.min_x < inner.max_x && inner.min_y < inner.max_y).then_some(inner);
            (r.expand(EDGE_HIT_MM), hole)
        }
        // The box every other point item is hit by: its bound plus 0.25 mm,
        // with its marks.
        None => (point_area(directive, nets, 0.75), None),
    })
}

/// Whether a click at `point` picks the directive `id`: near a region's
/// edge, or on a point directive's mark, flag, tag or glyph.
pub(super) fn hit(
    snapshot: &SchematicRenderSnapshot,
    nets: Option<&DirectiveNets>,
    id: uuid::Uuid,
    point: Point,
) -> bool {
    pick_area(snapshot, nets, id).is_some_and(|(area, hole)| {
        area.contains(point.x, point.y) && !hole.is_some_and(|h| h.contains(point.x, point.y))
    })
}

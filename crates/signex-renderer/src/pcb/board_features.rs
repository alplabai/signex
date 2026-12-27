//! The board's own geometry (#2234): the outline, and what its sketch baked
//! to. Cutouts and mounting holes draw as openings in the board, keepouts as
//! hatched outlines. Rules: `docs/PCB_SKETCH.md`, "Drawing the board".
//!
//! CLEAN ROOM DECLARATION
//! This module was written without reference to GPL-licensed software.
//! Sources: IPC-2612-1, wgpu/WGSL public docs.

use signex_gfx::primitive::circle::Circle;
use signex_gfx::primitive::line::LineSegment;
use signex_gfx::primitive::polygon::GpuPolygon;
use signex_gfx::scene::Scene;
use signex_gfx::style::ColorSlot;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_sketch::PocketFault;
use signex_types::sketch::attr::PocketSide;

use super::emit::{point_to_xy, with_alpha_mul};
use crate::theme::ResolvedTheme;

/// How much fainter a keepout's hatch is than its outline.
const KEEPOUT_HATCH_ALPHA: f32 = 0.5;
/// How much fainter a pocket's fill is than an opening's.
const POCKET_FILL_ALPHA: f32 = 0.5;
/// Stroke widths in board mm.
const EDGE_WIDTH_MM: f32 = 0.15;
const HATCH_WIDTH_MM: f32 = 0.08;
/// Distance between hatch lines, raised for a large region so it never
/// draws more than `MAX_HATCH_LINES`.
const HATCH_PITCH_MM: f32 = 1.0;
const MAX_HATCH_LINES: f32 = 400.0;

/// A mounting hole as drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct HoleInput {
    pub center: [f32; 2],
    pub drill_mm: f32,
}

/// A pocket (#2595): a board sketch cutout that stops short of the far
/// side, cut from the top unless `from_bottom`.
#[derive(Clone, Debug, PartialEq)]
pub struct PocketInput {
    pub ring: Vec<[f32; 2]>,
    /// The depth in mm; `None` while no depth is given.
    pub depth_mm: Option<f32>,
    pub from_bottom: bool,
    /// Why the pocket is not cut in the board's thickness
    /// (`PcbCutout::pocket_cut_depth`, the fabrication files' check);
    /// `None` for a pocket the 3D view and the STEP model cut.
    pub fault: Option<PocketFault>,
}

/// The outline, openings and keepouts of a board, in board mm.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoardFeaturesInput {
    /// The board outline, closing vertex not repeated; empty when unset.
    pub outline: Vec<[f32; 2]>,
    /// The cutouts through the board.
    pub cutouts: Vec<Vec<[f32; 2]>>,
    /// The cutouts that stop at a depth (#2595): not openings.
    pub pockets: Vec<PocketInput>,
    pub holes: Vec<HoleInput>,
    pub keepouts: Vec<Vec<[f32; 2]>>,
    /// The Board Outline row is hidden: no edge stroke on the outline, the
    /// cutouts or the hole rims. The openings still draw.
    pub edge_hidden: bool,
}

impl BoardFeaturesInput {
    pub fn from_board(board: &PcbBoard) -> Self {
        fn polygon(points: &[signex_types::pcb::Point]) -> Vec<[f32; 2]> {
            points.iter().copied().map(point_to_xy).collect()
        }
        let mut features = Self {
            outline: polygon(&board.outline),
            ..Self::default()
        };
        // The board sketch's cutouts and the placed parts' (#3201). A
        // pocket is not cut through: it is not an opening (#2595).
        let every = board.cutouts();
        let (through, pockets): (Vec<_>, Vec<_>) = every.iter().partition(|c| c.through);
        features.cutouts = through.iter().map(|c| polygon(&c.boundary)).collect();
        let thickness = board.effective_thickness_mm();
        features.pockets = pockets
            .iter()
            .map(|c| PocketInput {
                ring: polygon(&c.boundary),
                depth_mm: c.depth.map(|d| d as f32),
                from_bottom: c.side == PocketSide::Bottom,
                fault: c.pocket_cut_depth(thickness).err(),
            })
            .collect();
        // The board sketch's keepouts, then each placed part's own (#4357),
        // where the part puts them: mirrored on a bottom part.
        let owned = (board.footprints.iter())
            .flat_map(|fp| fp.placed_keepouts())
            .map(|k| polygon(&k.boundary));
        if let Some(sketch) = board.sketch.as_ref() {
            features.keepouts = sketch
                .keepouts
                .iter()
                .map(|k| polygon(&k.boundary))
                .collect();
            features.holes = sketch
                .holes
                .iter()
                .map(|h| HoleInput {
                    center: point_to_xy(h.position),
                    drill_mm: h.drill as f32,
                })
                .collect();
        }
        features.keepouts.extend(owned);
        features
    }
}

/// Append the board features to the overlay buckets of `scene`.
pub(super) fn emit(features: &BoardFeaturesInput, theme: &ResolvedTheme, scene: &mut Scene) {
    // The Board Outline layer's colour, the one its chip shows (#2363).
    let edge = theme.board_layer_color(super::BOARD_OUTLINE);
    let opening = theme.color(ColorSlot::BoardOpening);
    let keepout_color = theme.color(ColorSlot::Keepout);
    let keepout_hatch = with_alpha_mul(keepout_color, KEEPOUT_HATCH_ALPHA);
    let edge_shown = !features.edge_hidden;
    for cutout in features.cutouts.iter().filter(|c| c.len() >= 3) {
        scene.overlay_polygons.push(GpuPolygon {
            vertices: cutout.clone(),
            holes: Vec::new(),
            fill_color: opening,
            stroke_color: edge_shown.then_some(edge),
            stroke_width: if edge_shown { EDGE_WIDTH_MM } else { 0.0 },
        });
    }
    // A pocket keeps board under it: a fainter fill than an opening.
    let pocket_fill = with_alpha_mul(opening, POCKET_FILL_ALPHA);
    for pocket in features.pockets.iter().filter(|p| p.ring.len() >= 3) {
        scene.overlay_polygons.push(GpuPolygon {
            vertices: pocket.ring.clone(),
            holes: Vec::new(),
            fill_color: pocket_fill,
            stroke_color: edge_shown.then_some(edge),
            stroke_width: if edge_shown { EDGE_WIDTH_MM } else { 0.0 },
        });
    }
    for hole in features.holes.iter().filter(|h| h.drill_mm > 0.0) {
        let radius = hole.drill_mm * 0.5;
        // A filled disc (stroke width 0), then its rim.
        scene.overlay_circles.push(Circle {
            center: hole.center,
            radius,
            stroke_width: 0.0,
            color: opening,
        });
        if !edge_shown {
            continue;
        }
        scene.overlay_circles.push(Circle {
            center: hole.center,
            radius: (radius - EDGE_WIDTH_MM * 0.5).max(EDGE_WIDTH_MM * 0.5),
            stroke_width: EDGE_WIDTH_MM,
            color: edge,
        });
    }
    for keepout in features.keepouts.iter().filter(|k| k.len() >= 3) {
        push_loop(scene, keepout, keepout_color, EDGE_WIDTH_MM);
        for (p0, p1) in hatch(keepout) {
            scene
                .overlay_lines
                .push(line(p0, p1, keepout_hatch, HATCH_WIDTH_MM));
        }
    }
    if edge_shown && features.outline.len() >= 2 {
        push_loop(scene, &features.outline, edge, EDGE_WIDTH_MM);
    }
}

pub(super) fn line(p0: [f32; 2], p1: [f32; 2], color: [f32; 4], width: f32) -> LineSegment {
    LineSegment {
        p0,
        p1,
        width,
        color,
        style: 0,
        _pad: 0,
    }
}

/// The closed loop through `points` as line segments.
pub(super) fn push_loop(scene: &mut Scene, points: &[[f32; 2]], color: [f32; 4], width: f32) {
    for (i, &p0) in points.iter().enumerate() {
        let p1 = points[(i + 1) % points.len()];
        scene.overlay_lines.push(line(p0, p1, color, width));
    }
}

/// 45 degree hatch lines inside the closed `polygon` (even-odd), as
/// segments in board mm.
pub(super) fn hatch(polygon: &[[f32; 2]]) -> Vec<([f32; 2], [f32; 2])> {
    // Rotated frame: `u` runs along the hatch, `v` across it.
    let s = std::f32::consts::FRAC_1_SQRT_2;
    let rotated: Vec<(f32, f32)> = polygon
        .iter()
        .map(|p| ((p[0] + p[1]) * s, (p[1] - p[0]) * s))
        .collect();
    let (v_min, v_max) = rotated
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), &(_, v)| {
            (lo.min(v), hi.max(v))
        });
    if !(v_min.is_finite() && v_max.is_finite()) || v_max <= v_min {
        return Vec::new();
    }
    let pitch = HATCH_PITCH_MM.max((v_max - v_min) / MAX_HATCH_LINES);
    let mut out = Vec::new();
    let mut v = v_min + pitch * 0.5;
    while v < v_max {
        let mut crossings: Vec<f32> = Vec::new();
        for (i, &(ua, va)) in rotated.iter().enumerate() {
            let (ub, vb) = rotated[(i + 1) % rotated.len()];
            if (va <= v && v < vb) || (vb <= v && v < va) {
                crossings.push(ua + (v - va) / (vb - va) * (ub - ua));
            }
        }
        crossings.sort_by(f32::total_cmp);
        for pair in crossings.as_chunks::<2>().0.iter() {
            let back = |u: f32| [(u - v) * s, (u + v) * s];
            out.push((back(pair[0]), back(pair[1])));
        }
        v += pitch;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(size: f32) -> Vec<[f32; 2]> {
        vec![[0.0, 0.0], [size, 0.0], [size, size], [0.0, size]]
    }

    /// #2595: a pocket draws with a fainter fill than an opening.
    #[test]
    fn a_pocket_draws_fainter_than_an_opening() {
        let features = BoardFeaturesInput {
            cutouts: vec![square(5.0)],
            pockets: vec![PocketInput {
                ring: square(3.0),
                depth_mm: Some(0.5),
                from_bottom: false,
                fault: None,
            }],
            ..BoardFeaturesInput::default()
        };
        let mut scene = Scene::default();
        emit(&features, &ResolvedTheme::builtin_default(), &mut scene);
        assert_eq!(scene.overlay_polygons.len(), 2);
        let (opening, pocket) = (&scene.overlay_polygons[0], &scene.overlay_polygons[1]);
        assert!(pocket.fill_color[3] < opening.fill_color[3]);
    }

    #[test]
    fn hatch_lines_stay_inside_the_region() {
        let lines = hatch(&square(10.0));
        assert!(!lines.is_empty());
        for (p0, p1) in lines {
            for p in [p0, p1] {
                assert!((-1e-3..=10.001).contains(&p[0]), "{p:?}");
                assert!((-1e-3..=10.001).contains(&p[1]), "{p:?}");
            }
        }
    }

    #[test]
    fn a_huge_region_is_hatched_with_a_bounded_number_of_lines() {
        assert!(hatch(&square(100_000.0)).len() <= MAX_HATCH_LINES as usize + 1);
    }

    #[test]
    fn a_degenerate_region_has_no_hatch() {
        assert!(hatch(&[[0.0, 0.0], [1.0, 1.0]]).is_empty());
        assert!(hatch(&[]).is_empty());
    }

    #[test]
    fn openings_and_keepouts_reach_the_overlay_buckets() {
        let features = BoardFeaturesInput {
            outline: square(50.0),
            cutouts: vec![square(5.0)],
            pockets: Vec::new(),
            holes: vec![HoleInput {
                center: [4.0, 4.0],
                drill_mm: 3.2,
            }],
            keepouts: vec![square(10.0)],
            edge_hidden: false,
        };
        let mut scene = Scene::default();
        emit(&features, &ResolvedTheme::builtin_default(), &mut scene);
        assert_eq!(scene.overlay_polygons.len(), 1, "the cutout");
        assert_eq!(scene.overlay_circles.len(), 2, "the hole and its rim");
        assert!(scene.overlay_circles[0].is_filled());
        // Four keepout edges, its hatch, and four outline edges.
        assert!(scene.overlay_lines.len() > 8);
    }

    #[test]
    fn a_hidden_edge_drops_the_outline_cutout_rim_and_hole_rim() {
        let theme = ResolvedTheme::builtin_default();
        let edge = theme.color(ColorSlot::BoardEdge);
        let mut features = BoardFeaturesInput {
            outline: square(50.0),
            cutouts: vec![square(5.0)],
            holes: vec![HoleInput {
                center: [4.0, 4.0],
                drill_mm: 3.2,
            }],
            ..BoardFeaturesInput::default()
        };
        let draw = |features: &BoardFeaturesInput| {
            let mut scene = Scene::default();
            emit(features, &theme, &mut scene);
            scene
        };
        let shown = draw(&features);
        assert_eq!(
            shown
                .overlay_lines
                .iter()
                .filter(|l| l.color == edge)
                .count(),
            4
        );
        features.edge_hidden = true;
        let hidden = draw(&features);
        assert!(hidden.overlay_lines.iter().all(|l| l.color != edge));
        assert!(hidden.overlay_circles.iter().all(|c| c.color != edge));
        assert!(
            hidden
                .overlay_polygons
                .iter()
                .all(|p| p.stroke_color.is_none())
        );
        // The openings stay: the cutout fill and the hole disc.
        assert_eq!(hidden.overlay_polygons.len(), 1);
        assert_eq!(hidden.overlay_circles.len(), 1);
    }

    /// #2363: a colour the view gives the Board Outline draws the edge, as
    /// its chip shows; without one the edge keeps the palette colour.
    #[test]
    fn a_board_outline_colour_draws_the_edge() {
        let features = BoardFeaturesInput {
            outline: square(50.0),
            ..BoardFeaturesInput::default()
        };
        let palette = ResolvedTheme::builtin_default();
        let mut paint = crate::pcb::BoardPaint::default();
        paint.set_colour(crate::pcb::BOARD_OUTLINE, Some([255, 0, 0]));
        let painted = palette.clone().with_paint(paint);
        let mut scene = Scene::default();
        emit(&features, &painted, &mut scene);
        assert_eq!(scene.overlay_lines.len(), 4);
        let edge = palette.color(ColorSlot::BoardEdge);
        for l in &scene.overlay_lines {
            assert_eq!(l.color, [1.0, 0.0, 0.0, edge[3]]);
        }
        let mut scene = Scene::default();
        emit(&features, &palette, &mut scene);
        assert!(scene.overlay_lines.iter().all(|l| l.color == edge));
    }

    /// A board with one part at (10, 5), turned 0, on `layer`, owning a
    /// keepout over its local (1, 0)..(3, 2).
    fn board_with_owned_keepout(layer: &str) -> PcbBoard {
        turned_board_with_owned_keepout(layer, 0.0)
    }

    /// [`board_with_owned_keepout`] with the part turned `rotation` degrees.
    fn turned_board_with_owned_keepout(layer: &str, rotation: f64) -> PcbBoard {
        serde_json::from_value(serde_json::json!({
            "uuid": "00000000-0000-0000-0000-000000000001",
            "footprints": [{
                "uuid": "00000000-0000-0000-0000-000000000010",
                "reference": "ANT1", "footprint_id": "ANT",
                "position": {"x": 10.0, "y": 5.0}, "rotation": rotation, "layer": layer,
                "keepouts": [{
                    "uuid": "00000000-0000-0000-0000-000000000011",
                    "boundary": [{"x": 1.0, "y": 0.0}, {"x": 3.0, "y": 0.0},
                                 {"x": 3.0, "y": 2.0}, {"x": 1.0, "y": 2.0}],
                    "layers": ["TopCopper"],
                    "forbids": {"no_vias": true}
                }]
            }]
        }))
        .expect("a board")
    }

    /// #4357: a part's own keepout is drawn like a board keepout, where the
    /// part puts it: moved with the part on the top, mirrored about the
    /// part's origin on the bottom.
    #[test]
    fn an_owned_keepout_is_drawn_where_its_part_puts_it() {
        let top = BoardFeaturesInput::from_board(&board_with_owned_keepout("TopCopper"));
        assert_eq!(top.keepouts.len(), 1);
        assert!(top.keepouts[0].contains(&[11.0, 5.0]), "{:?}", top.keepouts);
        assert!(top.keepouts[0].contains(&[13.0, 7.0]), "{:?}", top.keepouts);

        let bottom = BoardFeaturesInput::from_board(&board_with_owned_keepout("BottomCopper"));
        assert_eq!(bottom.keepouts.len(), 1);
        assert!(
            bottom.keepouts[0].contains(&[9.0, 5.0]),
            "{:?}",
            bottom.keepouts
        );
        assert!(
            bottom.keepouts[0].contains(&[7.0, 7.0]),
            "{:?}",
            bottom.keepouts
        );

        let mut scene = Scene::default();
        emit(&top, &ResolvedTheme::builtin_default(), &mut scene);
        assert!(!scene.overlay_lines.is_empty(), "outlined and hatched");
    }

    /// A part turned 90 degrees draws its keepout turned with it, and a
    /// click inside the drawn outline picks the part: local (1, 0)..(3, 2)
    /// turns to x 8..10, y 6..8 about the part at (10, 5).
    #[test]
    fn a_turned_parts_keepout_is_drawn_and_picked_where_it_turns() {
        let board = turned_board_with_owned_keepout("TopCopper", 90.0);
        let drawn = BoardFeaturesInput::from_board(&board);
        assert_eq!(drawn.keepouts.len(), 1);
        for corner in [[10.0, 6.0], [10.0, 8.0], [8.0, 8.0], [8.0, 6.0]] {
            assert!(drawn.keepouts[0].contains(&corner), "{:?}", drawn.keepouts);
        }
        let index = pcb_geom::BoardIndex::build_selectable(&board);
        let mm = |x: f64, y: f64| pcb_geom::PointNm::new((x * 1e6) as i64, (y * 1e6) as i64);
        let part = pcb_geom::ItemRef::Footprint(uuid::Uuid::from_u128(0x10));
        assert_eq!(index.hit_point(mm(9.0, 7.0), 0), vec![part]);
        assert!(index.hit_point(mm(12.0, 6.0), 0).is_empty(), "unturned");
    }
}

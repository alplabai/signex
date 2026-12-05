//! #3513: a still board keeps the drawings the canvas puts in its overlay
//! pass, and leaves out the ratsnest and the DRC markers.

use signex_gfx::style::ColorSlot;
use signex_types::pcb_layer::{PcbLayer, TechnicalLayer};
use signex_types::violation::Severity;

use super::*;
use crate::pcb::{
    BoardFeaturesInput, DrcMarkerInput, GraphicInput, GraphicShapeInput, HoleInput, RatsnestInput,
};
use crate::scene_svg::{SceneSvgOptions, scene_extent_mm};

const TOP_SILK: PcbLayer = PcbLayer::Technical(TechnicalLayer::SilkscreenTop);

fn square(x0: f32, y0: f32, side: f32) -> Vec<[f32; 2]> {
    vec![
        [x0, y0],
        [x0 + side, y0],
        [x0 + side, y0 + side],
        [x0, y0 + side],
    ]
}

fn silk_line() -> GraphicInput {
    GraphicInput {
        shape: GraphicShapeInput::Line {
            p0: [-4.0, -3.0],
            p1: [4.0, -3.0],
        },
        layer: TOP_SILK,
        width_mm: 0.5,
        filled: false,
        dimmed: false,
        flat_ends: false,
    }
}

/// A 100 mm board with a cutout and a mounting hole, and a silkscreen line.
fn board() -> PcbSnapshot {
    PcbSnapshot {
        board_features: BoardFeaturesInput {
            outline: square(-50.0, -50.0, 100.0),
            cutouts: vec![square(-2.0, 1.0, 3.0)],
            holes: vec![HoleInput {
                center: [-4.0, 3.0],
                drill_mm: 1.6,
            }],
            ..BoardFeaturesInput::default()
        },
        graphics: vec![silk_line()],
        ..PcbSnapshot::default()
    }
}

fn lines(scene: &Scene) -> Vec<&signex_gfx::primitive::line::LineSegment> {
    (scene.drawings_front.iter())
        .filter_map(|item| match item {
            OrderedItem::Line(line) => Some(line),
            _ => None,
        })
        .collect()
}

#[test]
fn the_silkscreen_and_the_edge_stroke_are_drawn() {
    let theme = ResolvedTheme::builtin_default();
    let scene = still_scene(board(), &theme);
    let silk = theme.board_layer_color(TOP_SILK);
    let edge = theme.board_layer_color(crate::pcb::BOARD_OUTLINE);
    let drawn = lines(&scene);
    assert!(
        drawn
            .iter()
            .any(|l| l.color == silk && l.p0 == [-4.0, -3.0]),
        "the silkscreen line"
    );
    assert_eq!(
        drawn.iter().filter(|l| l.color == edge).count(),
        4,
        "the outline"
    );
    assert!(scene.overlay_lines.is_empty() && scene.overlay_circles.is_empty());
    assert!(
        scene.overlay_polygons.is_empty(),
        "nothing is left in the overlay"
    );
}

#[test]
fn cutouts_and_mounting_holes_are_drawn_open() {
    let theme = ResolvedTheme::builtin_default();
    let opening = theme.color(ColorSlot::BoardOpening);
    let scene = still_scene(board(), &theme);
    let cutout = scene.drawings_front.iter().any(|item| {
        matches!(item, OrderedItem::Polygon(p) if p.fill_color == opening && p.vertices.len() == 4)
    });
    assert!(cutout, "the cutout is an opening");
    let hole = scene.drawings_front.iter().any(|item| {
        matches!(item, OrderedItem::Circle(c) if c.is_filled() && c.color == opening && c.center == [-4.0, 3.0])
    });
    assert!(hole, "the mounting hole is an opening");
}

#[test]
fn the_ratsnest_and_drc_markers_are_left_out() {
    let theme = ResolvedTheme::builtin_default();
    let marked = board()
        .with_ratsnest_lines(vec![RatsnestInput {
            p0: [0.0, 0.0],
            p1: [9.0, 9.0],
            net: 1,
        }])
        .with_drc_markers(vec![DrcMarkerInput {
            center: [5.0, 5.0],
            radius_mm: 1.0,
            severity: Severity::Error,
            violation_type: None,
        }]);
    let (with, without) = (still_scene(marked, &theme), still_scene(board(), &theme));
    assert_eq!(with.drawings_front, without.drawings_front);
    assert_eq!(with.lines, without.lines);
    assert_eq!(with.circles, without.circles);
    assert_eq!(with.polygons, without.polygons);
    assert!(with.overlay_lines.is_empty() && with.overlay_circles.is_empty());
    assert!(with.overlay_polygons.is_empty());
}

/// The front drawings are the canvas's overlay buckets, in its order.
#[test]
fn the_drawings_are_the_canvas_overlay_in_its_order() {
    let theme = ResolvedTheme::builtin_default();
    let mut window = Scene::default();
    PcbRenderer::build_scene(&board(), &theme, DirtyFlags::OVERLAY, &mut window);
    let expected: Vec<OrderedItem> = (window.overlay_lines.iter().cloned())
        .map(OrderedItem::Line)
        .chain(
            window
                .overlay_circles
                .iter()
                .cloned()
                .map(OrderedItem::Circle),
        )
        .chain(
            window
                .overlay_polygons
                .iter()
                .cloned()
                .map(OrderedItem::Polygon),
        )
        .collect();
    assert!(!expected.is_empty());
    assert_eq!(still_scene(board(), &theme).drawings_front, expected);
}

/// A board with no outline and only a silkscreen drawing has something to
/// draw, as it had before the render moved to the window's scene.
#[test]
fn silkscreen_alone_has_an_extent() {
    let snapshot = PcbSnapshot {
        graphics: vec![silk_line()],
        ..PcbSnapshot::default()
    };
    let scene = still_scene(snapshot, &ResolvedTheme::builtin_default());
    let extent = scene_extent_mm(&scene, &SceneSvgOptions::new([0.0, 0.0, 0.0, 1.0]));
    let [x0, _, x1, _] = extent.expect("the silkscreen is drawn");
    assert!(x0 < -3.9 && x1 > 3.9, "{x0}..{x1}");
}

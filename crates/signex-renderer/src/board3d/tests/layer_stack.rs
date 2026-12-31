//! The board's physical stack in the scene: what a ray straight at a face
//! meets first, and where each layer sits.

use pcb_geom::PointNm;
use signex_types::pcb::LayerStack;
use signex_types::pcb_pad_mask::MaskValue;
use signex_types::pcb_stack::{StackLayer, StackLayerKind};

use super::*;
use crate::board3d::layers::{ArtInput, board_art, mask_over_copper};
use crate::board3d::stack::StackHeights;
use crate::pcb::{GraphicInput, GraphicShapeInput};

/// A place on the test board with nothing on it but the mask.
const BARE: [f32; 2] = [25.0, -27.0];
/// On U1's top pad, U2's bottom pad and the via's copper ring.
const TOP_PAD: [f32; 2] = [10.0, -10.0];
const BOTTOM_PAD: [f32; 2] = [30.0, -15.0];
const VIA_RING: [f32; 2] = [40.2, -20.0];
const VIA_CENTRE: [f32; 2] = [40.0, -20.0];
/// On the tracks of [`routed`].
const TOP_TRACK: [f32; 2] = [12.0, -25.0];
const BOTTOM_TRACK: [f32; 2] = [12.0, -5.0];

/// The test board with a track on each outer layer.
fn routed() -> PcbBoard {
    let mut board = board();
    board.segments = vec![track(20, "TopCopper", 25.0), track(21, "BottomCopper", 5.0)];
    board
}

/// `board`'s scene with the part bodies hidden, so a ray meets the layers.
fn layers_of(board: &PcbBoard) -> BoardScene3d {
    let mut view = PcbLayerView::default();
    view.toggle_visibility(PcbLayer::Technical(TechnicalLayer::Body3dTop));
    view.toggle_visibility(PcbLayer::Technical(TechnicalLayer::Body3dBottom));
    build(board, &view, &HashMap::new())
}

/// The colour of the first triangle a ray straight at `side` meets at `at`.
fn seen(scene: &BoardScene3d, at: [f32; 2], side: Face) -> [f32; 4] {
    let (z, dir) = match side {
        Face::Top => (10.0, DOWN),
        Face::Bottom => (-10.0, UP),
    };
    first_hit(scene, [at[0], at[1], z], dir)
        .expect("the ray meets the board")
        .1
}

/// How far a ray from `origin` along `dir` runs to the first triangle of
/// the scene it meets, and that triangle's colour; `None` when it meets
/// none.
fn first_hit(scene: &BoardScene3d, origin: [f32; 3], dir: [f32; 3]) -> Option<(f32, [f32; 4])> {
    let mut nearest: Option<(f32, [f32; 4])> = None;
    for first in (0..scene.scene.indices.len() as u32).step_by(3) {
        if let Some(t) = scene.scene.ray_hit(first..first + 3, origin, dir)
            && nearest.is_none_or(|(n, _)| t < n)
        {
            let vertex = scene.scene.indices[first as usize] as usize;
            nearest = Some((t, scene.scene.vertices[vertex].color));
        }
    }
    nearest
}

#[test]
fn a_track_under_the_mask_reads_as_raised_mask_on_both_sides() {
    let scene = layers_of(&routed());
    let raised = mask_over_copper(colors().mask);
    assert_ne!(raised, colors().mask, "copper lifts the mask's colour");
    for (at, side) in [(TOP_TRACK, Face::Top), (BOTTOM_TRACK, Face::Bottom)] {
        let color = seen(&scene, at, side);
        assert_eq!(color, raised, "{side:?}");
        assert_ne!(color, colors().copper, "{side:?}");
    }
    assert_eq!(seen(&scene, BARE, Face::Top), colors().mask);
    assert_eq!(seen(&scene, BARE, Face::Bottom), colors().mask);
}

#[test]
fn a_pad_opening_shows_copper_in_its_finish() {
    let scene = layers_of(&routed());
    assert_eq!(seen(&scene, TOP_PAD, Face::Top), colors().finish);
    assert_eq!(seen(&scene, BOTTOM_PAD, Face::Bottom), colors().finish);
    assert_eq!(
        seen(&scene, TOP_PAD, Face::Bottom),
        colors().mask,
        "a top pad does not open the bottom mask"
    );
}

#[test]
fn an_untented_via_shows_its_annulus_on_both_sides() {
    let scene = layers_of(&board());
    assert_eq!(seen(&scene, VIA_RING, Face::Top), colors().finish);
    assert_eq!(seen(&scene, VIA_RING, Face::Bottom), colors().finish);
}

/// #4469: a via with no mask settings is covered on both sides, as the
/// fabrication output makes it: no finish on its ring, the mask over its
/// drill.
#[test]
fn a_via_with_no_mask_settings_is_covered_on_both_sides() {
    let mut board = board();
    board.vias[0].attributes = Default::default();
    let scene = layers_of(&board);
    let raised = mask_over_copper(colors().mask);
    for side in [Face::Top, Face::Bottom] {
        assert_eq!(seen(&scene, VIA_RING, side), raised, "{side:?}");
        assert_eq!(seen(&scene, VIA_CENTRE, side), raised, "{side:?}");
    }
}

#[test]
fn a_tented_via_has_no_exposed_copper_on_its_tented_side() {
    let mut board = board();
    board.vias[0].attributes.top.tented = true;
    let scene = layers_of(&board);
    let raised = mask_over_copper(colors().mask);
    assert_eq!(seen(&scene, VIA_RING, Face::Top), raised);
    assert_eq!(
        seen(&scene, VIA_CENTRE, Face::Top),
        raised,
        "the mask spans the drill"
    );
    assert_eq!(
        seen(&scene, VIA_RING, Face::Bottom),
        colors().finish,
        "tenting is per side"
    );
}

/// #3499: a via whose top ring was removed shows no copper ring on top;
/// its bottom ring stays.
#[test]
fn a_removed_via_ring_shows_no_copper_on_its_layer() {
    let mut board = board();
    board.vias[0].removed_rings = vec!["TopCopper".into()];
    let scene = layers_of(&board);
    assert_ne!(seen(&scene, VIA_RING, Face::Top), colors().finish);
    assert_eq!(seen(&scene, VIA_RING, Face::Bottom), colors().finish);
}

/// #3499: on a face whose ring was removed, an untented via's mask opens
/// from the hole's edge, as the design rule check reads it, so the mask
/// covers where the ring was; the other face opens round its ring.
#[test]
fn a_removed_via_ring_opens_the_mask_only_round_the_hole() {
    let mut board = board();
    board.vias[0].removed_rings = vec!["TopCopper".into()];
    let scene = layers_of(&board);
    assert_eq!(seen(&scene, VIA_RING, Face::Top), colors().mask);
    assert_ne!(seen(&scene, VIA_RING, Face::Bottom), colors().mask);
}

/// #4469: a blind via open on both sides shows its ring on the top it
/// reaches; the bottom it does not reach has no ring and no opening, only
/// the mask, as the mask image has none there.
#[test]
fn a_blind_via_shows_nothing_on_the_face_it_does_not_reach() {
    let mut board = board();
    let via = &mut board.vias[0];
    via.via_type = ViaType::Blind;
    via.layers = vec!["TopCopper".into(), "Inner1Copper".into()];
    let scene = layers_of(&board);
    assert_eq!(seen(&scene, VIA_RING, Face::Top), colors().finish);
    assert_eq!(seen(&scene, VIA_RING, Face::Bottom), colors().mask);
}

/// #4469: an open via side opens as the mask image cuts it, grown by the
/// board's mask rule as well as by its own expansion; a rule that shrinks
/// it to nothing leaves the side covered.
#[test]
fn a_via_opening_reads_the_boards_mask_rule() {
    // 0.35 mm from the centre: past the 0.3 mm ring, inside a 0.1 mm rule.
    const PAST_RING: [f32; 2] = [40.35, -20.0];
    let mut board = board();
    assert_eq!(
        seen(&layers_of(&board), PAST_RING, Face::Top),
        colors().mask
    );
    board.options.mask_expansion.solder = MaskValue::Length { mm: 0.1 };
    let scene = layers_of(&board);
    assert_ne!(seen(&scene, PAST_RING, Face::Top), colors().mask);
    assert_ne!(seen(&scene, PAST_RING, Face::Bottom), colors().mask);
    board.options.mask_expansion.solder = MaskValue::Percent { pct: -100.0 };
    let scene = layers_of(&board);
    let raised = mask_over_copper(colors().mask);
    assert_eq!(seen(&scene, VIA_RING, Face::Top), raised, "covered");
    assert_eq!(
        seen(&scene, VIA_CENTRE, Face::Top),
        raised,
        "over the drill"
    );
}

/// #2581: a track with a manual mask expansion bares its copper in the
/// finish; tented on its own side it is covered again, and tenting the
/// other side changes nothing.
#[test]
fn a_tented_track_has_no_exposed_copper_on_its_tented_side() {
    use signex_types::pcb::MaskExpansion;
    let opened = |top: bool, bottom: bool| {
        let mut board = routed();
        let attributes = &mut board.segments[0].attributes;
        attributes.solder_mask = MaskExpansion::Manual { mm: 0.05 };
        attributes.tented_top = top;
        attributes.tented_bottom = bottom;
        seen(&layers_of(&board), TOP_TRACK, Face::Top)
    };
    assert_eq!(opened(false, false), colors().finish);
    assert_eq!(opened(false, true), colors().finish, "not its side");
    assert_eq!(opened(true, false), mask_over_copper(colors().mask));
}

#[test]
fn copper_lies_between_the_laminate_and_the_mask_on_both_sides() {
    let board = routed();
    let scene = layers_of(&board);
    let heights = StackHeights::of(&board, 1.6);
    assert!(heights.bottom_core < heights.top_core);
    let (lo, hi) = z_span(&scene, Layer3d::Copper(Face::Top));
    assert!(
        lo > heights.top_core && hi < heights.mask(Face::Top),
        "{lo} {hi}"
    );
    let (lo, hi) = z_span(&scene, Layer3d::Copper(Face::Bottom));
    assert!(
        hi < heights.bottom_core && lo > heights.mask(Face::Bottom),
        "{lo} {hi}"
    );
}

/// #4272: a self-crossing solid zone is copper as the Gerber writes it
/// (`pcb_geom::normalised`, #4155). The bowtie is uneven: its edges cross
/// at (23.75, 8.75), a small left lobe (11.25 mm²) and a large right one
/// (31.25 mm²). The layer's join winds each outer ring counter-clockwise by
/// its total signed area, so the large lobe counts +1 and the small one -1;
/// the track along y = 8 counts +1. Joined raw, the track inside the small
/// lobe summed to 0 and was no copper: (21, 8) is the probe that fails
/// without the fix. Normalised first, the bowtie is all it encloses and
/// every probe is copper. The fab side is cross-checked in signex-app
/// (`board_output::tests_glb`).
#[test]
fn a_self_crossing_solid_zone_is_the_copper_the_gerber_writes() {
    let mut board = board();
    let bowtie = [(20.0, 5.0), (30.0, 15.0), (30.0, 5.0), (20.0, 11.0)];
    board.zones = vec![
        serde_json::from_value(serde_json::json!({
            "uuid": Uuid::from_u128(0x4272).to_string(),
            "net": 1,
            "net_name": "GND",
            "layer": "TopCopper",
            "fill_type": "solid",
            "outline": bowtie.map(|(x, y)| serde_json::json!({"x": x, "y": y})),
        }))
        .expect("a zone"),
    ];
    board.segments = vec![Segment {
        uuid: Uuid::from_u128(0x4273),
        start: Point::new(20.5, 8.0),
        end: Point::new(29.0, 8.0),
        width: 0.5,
        layer: "TopCopper".into(),
        net: 1,
        locked: false,
        attributes: Default::default(),
        unknown_columns: Default::default(),
    }];
    let every = PcbSnapshot::from_board(&board);
    let view = PcbLayerView::default();
    let shown = PcbSnapshot::from_board_with_view(&board, &view);
    let heights = StackHeights::of(&board, 1.6);
    let outline: [[f32; 2]; 4] = [[0.0, 0.0], [50.0, 0.0], [50.0, -30.0], [0.0, -30.0]];
    let art = board_art(&ArtInput {
        board: &board,
        every: &every,
        shown: &shown,
        view: &view,
        outline: &outline,
        heights: &heights,
    });
    let copper = |x: f64, y: f64| {
        let at = PointNm::new((x * 1e6) as i64, (-y * 1e6) as i64);
        (art.top.covered_copper.iter())
            .chain(&art.top.finish)
            .any(|piece| piece.contains_point(at))
    };
    // The track in the small lobe (the probe that fails unfixed), the track
    // in the large lobe, and each lobe off the track.
    for (x, y) in [(21.0, 8.0), (28.0, 8.0), (21.2, 7.0), (28.0, 11.0)] {
        assert!(copper(x, y), "copper at ({x}, {y})");
    }
}

/// The top silk of the test board with U1's pad changed by `edit`, and a
/// silk line across that pad (which spans x 9 to 11 at y 10), with the
/// stack's heights.
fn silk_across_u1(edit: impl FnOnce(&mut Pad)) -> (Vec<pcb_geom::Polygon>, StackHeights) {
    let mut board = board();
    edit(&mut board.footprints[0].pads[0]);
    let every = PcbSnapshot::from_board(&board);
    let view = PcbLayerView::default();
    let mut shown = PcbSnapshot::from_board_with_view(&board, &view);
    shown.graphics.push(GraphicInput {
        shape: GraphicShapeInput::Line {
            p0: [5.0, 10.0],
            p1: [15.0, 10.0],
        },
        layer: PcbLayer::Technical(TechnicalLayer::SilkscreenTop),
        width_mm: 0.2,
        filled: false,
        dimmed: false,
        flat_ends: false,
    });
    let heights = StackHeights::of(&board, 1.6);
    let outline: [[f32; 2]; 4] = [[0.0, 0.0], [50.0, 0.0], [50.0, -30.0], [0.0, -30.0]];
    let art = board_art(&ArtInput {
        board: &board,
        every: &every,
        shown: &shown,
        view: &view,
        outline: &outline,
        heights: &heights,
    });
    (art.top.silk, heights)
}

/// Whether `silk` inks the line's point at `x_mm`.
fn inked(silk: &[pcb_geom::Polygon], x_mm: i64) -> bool {
    let at = PointNm::new(x_mm * 1_000_000, -10_000_000);
    silk.iter().any(|piece| piece.contains_point(at))
}

#[test]
fn silk_stands_on_the_mask_and_stays_out_of_its_openings() {
    let (silk, heights) = silk_across_u1(|_| {});
    assert!(inked(&silk, 7), "beside the pad");
    assert!(!inked(&silk, 10), "not over the opening");
    assert!(heights.silk(Face::Top) > heights.mask(Face::Top));
    assert!(heights.silk(Face::Bottom) < heights.mask(Face::Bottom));
}

/// U1's pad made a custom 2 x 2 mm outline; `closed` gives it an
/// expansion that leaves no opening.
fn custom(closed: bool) -> impl FnOnce(&mut Pad) {
    move |pad: &mut Pad| {
        pad.shape = PadShape::Custom;
        pad.custom_outline = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .map(|(x, y)| Point::new(x, y))
            .to_vec();
        if closed {
            pad.mask.solder = Some(signex_types::pcb_pad_mask::MaskValue::Percent { pct: -100.0 });
        }
    }
}

/// #4298: a custom pad whose own expansion leaves no opening opens no mask
/// in the 3D view, as the mask Gerber has no opening for it: the silk is
/// not cleared over it. With its opening the silk stays off it.
#[test]
fn a_custom_pad_whose_expansion_closes_its_opening_opens_no_mask() {
    let (open, _) = silk_across_u1(custom(false));
    assert!(!inked(&open, 10), "the open pad clears the silk");
    let (closed, _) = silk_across_u1(custom(true));
    assert!(inked(&closed, 10), "no opening to clear the silk");
}

/// #4298: the opening is decided on the face: a pad whose size on top stays
/// open under its expansion opens the top, though its base size closes.
#[test]
fn a_pad_open_on_its_top_size_opens_the_top_though_its_base_closes() {
    use signex_types::pcb::LayerSizes;
    let (silk, _) = silk_across_u1(|pad: &mut Pad| {
        let top = pad.size;
        pad.size = Point::new(0.3, 0.3);
        pad.layer_sizes = Some(LayerSizes::TopMiddleBottom {
            top,
            middle: Point::new(0.3, 0.3),
            bottom: Point::new(0.3, 0.3),
        });
        pad.mask.solder = Some(signex_types::pcb_pad_mask::MaskValue::Length { mm: -0.2 });
    });
    assert!(!inked(&silk, 10), "the top opening clears the silk");
}

/// Every vertex is one of the materials: nothing carries a layer colour.
#[test]
fn every_vertex_is_drawn_in_a_material() {
    let c = colors();
    let rgb = |color: [f32; 4]| [color[0], color[1], color[2]];
    let materials = [
        rgb(c.mask),
        rgb(mask_over_copper(c.mask)),
        rgb(c.substrate),
        rgb(c.copper),
        rgb(c.finish),
        rgb(c.silk),
        rgb(c.body),
    ];
    let scene = scene_of(&routed());
    for vertex in &scene.scene.vertices {
        assert!(materials.contains(&rgb(vertex.color)), "{:?}", vertex.color);
    }
}

/// A stack of four copper layers: top, Inner1, Inner2 and bottom.
pub(super) fn four_layers() -> LayerStack {
    let copper = |layer: &str| StackLayer {
        layer: layer.into(),
        ..StackLayer::new(StackLayerKind::Signal)
    };
    let core = || StackLayer {
        thickness_mm: 0.5,
        ..StackLayer::new(StackLayerKind::Dielectric)
    };
    let mask = || StackLayer::new(StackLayerKind::SolderMask);
    LayerStack {
        layers: vec![
            mask(),
            copper("TopCopper"),
            core(),
            copper("Inner1Copper"),
            core(),
            copper("Inner2Copper"),
            core(),
            copper("BottomCopper"),
            mask(),
        ],
        ..LayerStack::default()
    }
}

/// Inner copper stays inside the laminate until the board is taken apart;
/// apart, every real layer stands in stack order on its side.
#[test]
fn the_explode_keeps_every_layer_in_stack_order() {
    let mut board = board();
    board.stackup = Some(four_layers());
    let scene = scene_of(&board);
    let heights = StackHeights::of(&board, 1.6);
    let upper = Layer3d::InnerCopper {
        face: Face::Top,
        rank: 1,
    };
    let lower = Layer3d::InnerCopper {
        face: Face::Bottom,
        rank: 1,
    };
    for layer in [upper, lower] {
        let (lo, hi) = z_span(&scene, layer);
        assert!(
            lo > heights.bottom_core && hi < heights.top_core,
            "{layer:?}"
        );
    }

    let apart = scene.exploded(Explode {
        amount: 1.0,
        ..Explode::ASSEMBLED
    });
    let top = [
        z_span(&apart, upper),
        z_span(&apart, Layer3d::Copper(Face::Top)),
        z_span(&apart, Layer3d::Mask(Face::Top)),
        z_span(&apart, Layer3d::Part(Face::Top)),
    ];
    assert!(top[0].0 > heights.top_core, "inner copper leaves the core");
    assert!(top.windows(2).all(|p| p[0].1 < p[1].0), "{top:?}");
    let bottom = [
        z_span(&apart, lower),
        z_span(&apart, Layer3d::Copper(Face::Bottom)),
        z_span(&apart, Layer3d::Mask(Face::Bottom)),
        z_span(&apart, Layer3d::Part(Face::Bottom)),
    ];
    assert!(
        bottom[0].1 < heights.bottom_core,
        "inner copper leaves the core"
    );
    assert!(bottom.windows(2).all(|p| p[0].0 > p[1].1), "{bottom:?}");
}

mod custom_pad_openings;
mod layer_sizes;
mod mounting_holes;

//! A non-plated mounting hole, from the board sketch or a footprint's
//! non-plated pad, is a real opening in 3D: open through the laminate, both
//! masks and the copper, its wall bare laminate with no plating.

use crate::board3d::copper::ROUND_SEGMENTS;

use super::*;

/// The hole's centre in the 3D frame.
const CENTRE: [f32; 2] = [HOLE_AT.0 as f32, -(HOLE_AT.1 as f32)];
/// 2 mm from the centre on the tracks across the hole.
const ON_TRACK: [f32; 2] = [CENTRE[0] + 2.0, CENTRE[1]];
/// 2 mm from the centre, off the tracks.
const BESIDE: [f32; 2] = [CENTRE[0], CENTRE[1] - 2.0];

/// The hole is open down its axis from either side, and a level ray from
/// its centre meets its wall at the drill's edge, in bare laminate.
fn assert_open_and_unplated(board: &PcbBoard, scene: &BoardScene3d) {
    assert_eq!(scene.dropped_holes, 0, "the hole is cut");
    let down_the_axis = |z: f32, dir: [f32; 3]| first_hit(scene, [CENTRE[0], CENTRE[1], z], dir);
    assert_eq!(down_the_axis(10.0, DOWN), None, "open from the top");
    assert_eq!(down_the_axis(-10.0, UP), None, "open from the bottom");

    // Inside the laminate and off the wall's triangle edges.
    let heights = StackHeights::of(board, 1.6);
    let z = (heights.bottom_core + heights.top_core) * 0.5 + 0.07;
    let turn = std::f32::consts::TAU * 0.3 / ROUND_SEGMENTS as f32;
    let (t, color) = first_hit(
        scene,
        [CENTRE[0], CENTRE[1], z],
        [turn.cos(), turn.sin(), 0.0],
    )
    .expect("the hole has a wall");
    let radius = (HOLE_DRILL * 0.5) as f32;
    assert!(t > radius - 0.1 && t < radius + 1e-3, "at the drill: {t}");
    assert_eq!(color, colors().substrate, "laminate, no plating barrel");
}

#[test]
fn a_non_plated_sketch_hole_opens_core_mask_and_copper() {
    let board = sketch_mounting_hole();
    let scene = layers_of(&board);
    assert_open_and_unplated(&board, &scene);
    // The mask stops at the hole's edge; the tracks run under it up to the
    // hole and are cut there.
    for side in [Face::Top, Face::Bottom] {
        assert_eq!(seen(&scene, BESIDE, side), colors().mask, "{side:?}");
        let raised = mask_over_copper(colors().mask);
        assert_eq!(seen(&scene, ON_TRACK, side), raised, "{side:?}");
    }
}

#[test]
fn a_non_plated_pad_hole_opens_core_mask_and_copper_with_no_ring() {
    let board = npth_mounting_hole();
    let scene = layers_of(&board);
    assert_open_and_unplated(&board, &scene);
    // The pad opens both masks round the hole and has no copper ring: the
    // laminate shows beside the hole; a track running into the opening
    // shows its finish up to the hole and is cut there.
    for side in [Face::Top, Face::Bottom] {
        assert_eq!(seen(&scene, BESIDE, side), colors().substrate, "{side:?}");
        assert_eq!(seen(&scene, ON_TRACK, side), colors().finish, "{side:?}");
    }
}

use signex_types::pcb::{LayerDef, PcbBoard, Point};
use signex_types::pcb_sketch::{BoardSketch, PcbCutout};
use signex_types::pcb_stack::{LayerStack, StackLayerKind};
use signex_types::zone_pour::POUR_FILL;

use super::*;
use crate::tool_fixture::{empty_board, zone};
use crate::zone_fill::zone_fills;

const LAYERS: [&str; 4] = ["TopCopper", "Inner1Copper", "Inner2Copper", "BottomCopper"];

/// A 1.6 mm four-layer board with no stored stack (the derived one: mask
/// 0.01, copper 0.035, dielectric 0.48 mm) and a net-1 pour over
/// (-10,-10)..(10,10) on each copper layer, clearance 0.5 mm.
fn board() -> PcbBoard {
    let mut board = empty_board();
    board.layers = LAYERS
        .iter()
        .enumerate()
        .map(|(i, name)| LayerDef {
            id: i as u8,
            name: (*name).into(),
            layer_type: "signal".into(),
            display_name: String::new(),
        })
        .collect();
    for (i, layer) in LAYERS.iter().enumerate() {
        let mut pour = zone(10 + i as u128, 1, POUR_FILL, (-10.0, -10.0, 10.0, 10.0));
        pour.layer = (*layer).into();
        pour.clearance = 0.5;
        board.zones.push(pour);
    }
    board
}

/// A pocket over (-1,-1)..(1,1) cut `depth` mm from `side`.
fn pocket(depth: f64, side: PocketSide) -> PcbCutout {
    PcbCutout {
        uuid: Uuid::from_u128(50),
        boundary: vec![
            Point::new(-1.0, -1.0),
            Point::new(1.0, -1.0),
            Point::new(1.0, 1.0),
            Point::new(-1.0, 1.0),
        ],
        edge_radius: 0.0,
        through: false,
        depth: Some(depth),
        side,
    }
}

fn with_pocket(mut board: PcbBoard, pocket: PcbCutout) -> PcbBoard {
    board.sketch = Some(BoardSketch {
        cutouts: vec![pocket],
        ..Default::default()
    });
    board
}

/// The copper area of each layer's pour, mm², top to bottom.
fn areas(board: &PcbBoard) -> Vec<f64> {
    let fills = zone_fills(board);
    (0..LAYERS.len())
        .map(|i| fills.of(i).expect("filled").area_mm2())
        .collect()
}

/// Which layers lost copper against the board without the pocket.
fn voided(board: &PcbBoard) -> Vec<bool> {
    let full = areas(&self::board());
    areas(board)
        .iter()
        .zip(full)
        .map(|(area, full)| {
            assert!(*area <= full + 1e-9);
            // The 2 x 2 mm pocket grown by the 0.5 mm clearance is about
            // 8.8 mm².
            full - area > 8.0
        })
        .collect()
}

/// #3206: a top pocket 0.3 mm deep on a 1.6 mm four-layer stack takes the
/// top copper only; the inner and bottom pours fill under it as if it were
/// not there, so the inner pour's copper is unchanged.
#[test]
fn a_shallow_top_pocket_voids_only_the_top_copper() {
    let b = with_pocket(board(), pocket(0.3, PocketSide::Top));
    assert_eq!(voided(&b), [true, false, false, false]);
    let (with, without) = (zone_fills(&b), zone_fills(&board()));
    for inner in 1..3 {
        let piece = &with.of(inner).expect("filled").pieces;
        assert_eq!(piece.len(), 1, "the inner pour stays one piece");
        assert_eq!(piece, &without.of(inner).expect("filled").pieces);
    }
    assert!(with.unresolved_pockets().is_empty());
}

/// #3206: the same pocket cut from the bottom takes the bottom copper only.
#[test]
fn a_shallow_bottom_pocket_voids_only_the_bottom_copper() {
    let b = with_pocket(board(), pocket(0.3, PocketSide::Bottom));
    assert_eq!(voided(&b), [false, false, false, true]);
}

/// #3206: a pocket past the top of the second copper layer (0.525 mm down)
/// takes the first two layers; one that stops short of it the first.
#[test]
fn a_pocket_deeper_than_the_second_layers_top_voids_both() {
    let b = with_pocket(board(), pocket(0.6, PocketSide::Top));
    assert_eq!(voided(&b), [true, true, false, false]);
    let short = with_pocket(board(), pocket(0.5, PocketSide::Top));
    assert_eq!(voided(&short), [true, false, false, false]);
}

/// #3206: the pocket is kept the pour's clearance away: a 2 x 2 mm pocket
/// grown by 0.5 mm leaves about 8.785 mm² of the top pour out, not 4.
#[test]
fn a_pocket_is_cleared_by_the_pours_clearance() {
    let b = with_pocket(board(), pocket(0.3, PocketSide::Top));
    let lost = areas(&board())[0] - areas(&b)[0];
    let grown = 4.0 + 4.0 * 2.0 * 0.5 + std::f64::consts::PI * 0.25;
    assert!((lost - grown).abs() < 0.05, "{lost} mm² left out");
}

/// #3206: a stored stack with a dielectric row of no thickness cannot place
/// the pocket: every layer is voided and the pocket is named for Messages.
#[test]
fn an_unresolved_stack_voids_every_layer_and_names_the_pocket() {
    let mut b = with_pocket(board(), pocket(0.3, PocketSide::Top));
    let mut stack = LayerStack::derived(&b.layers, b.thickness);
    let dielectric = stack
        .layers
        .iter_mut()
        .find(|row| row.kind == StackLayerKind::Dielectric)
        .expect("a dielectric row");
    dielectric.thickness_mm = 0.0;
    b.stackup = Some(stack);
    assert_eq!(voided(&b), [true, true, true, true]);
    assert_eq!(zone_fills(&b).unresolved_pockets(), [Uuid::from_u128(50)]);
    assert_eq!(
        pocket_copper(&b, &b.cutouts()[0]),
        Some(PocketCopper::Unresolved)
    );
}

/// #3206: a stored stack is read before the derived one: with a thick
/// top dielectric the second layer lies deeper.
#[test]
fn a_stored_stack_places_the_layers() {
    let mut b = with_pocket(board(), pocket(0.6, PocketSide::Top));
    let mut stack = LayerStack::derived(&b.layers, b.thickness);
    let first = stack
        .layers
        .iter()
        .position(|row| row.kind == StackLayerKind::Dielectric)
        .expect("a dielectric row");
    stack.layers[first].thickness_mm = 0.7;
    b.stackup = Some(stack);
    assert_eq!(voided(&b), [true, false, false, false]);
}

/// #3206: a pocket no output cuts (no depth, or one through the board's
/// thickness) takes no copper, as before; a through cutout is the board
/// outline's, not a pocket.
#[test]
fn a_pocket_no_output_cuts_takes_no_copper() {
    let b = board();
    let mut none = pocket(0.3, PocketSide::Top);
    none.depth = None;
    assert_eq!(pocket_copper(&b, &none), None);
    assert_eq!(pocket_copper(&b, &pocket(1.6, PocketSide::Top)), None);
    let mut through = pocket(0.3, PocketSide::Top);
    through.through = true;
    assert_eq!(pocket_copper(&b, &through), None);
    assert_eq!(voided(&with_pocket(board(), none)), [false; 4]);
}

/// #3206: a pour on a copper layer the stack does not place cannot be told
/// apart from the pocket's depth, so the pocket takes its copper.
#[test]
fn a_layer_the_stack_does_not_place_counts_as_reached() {
    let copper = PocketCopper::Layers {
        reached: 1,
        known: 1 | 1 << 31,
    };
    assert!(copper.reaches(1));
    assert!(!copper.reaches(1 << 31));
    assert!(copper.reaches(1 << 1), "Inner 1 is not in the stack");
}

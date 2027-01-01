//! #4518: on a layer where a plated pad has no land (a pad of no size, or
//! its ring removed there), a pour clears its drill by its clearance for
//! every net, its own included, and makes no relief spokes. Where the pad
//! has a land nothing changes.

use signex_types::pcb::{DrillDef, LayerSizes, PadType, PcbBoard, Point, Zone};
use signex_types::zone_pour::POUR_FILL;

use crate::tool_fixture::{empty_board, pad_part, zone};
use crate::units::PointNm;
use crate::zone_fill::zone_fills;

/// A net-1 pour 0.2 mm clear over (0,0)..(10,10) on `layer`, its relief
/// on or off with a 0.5 mm air gap and 0.3 mm spokes, and a part at (5,5)
/// whose one pad is a plated 1 mm drill in a round land of `size`, on
/// `net`.
fn board(layer: &str, relief: bool, size: f64, net: u32) -> PcbBoard {
    let mut board = empty_board();
    board.zones.push(Zone {
        clearance: 0.2,
        layer: layer.into(),
        thermal_relief: relief,
        thermal_gap: 0.5,
        thermal_width: 0.3,
        ..zone(1, 1, POUR_FILL, (0.0, 0.0, 10.0, 10.0))
    });
    let mut part = pad_part(10, (5.0, 5.0), size, net);
    let pad = &mut part.pads[0];
    pad.pad_type = PadType::Thru;
    pad.layers = vec!["TopCopper".into(), "BottomCopper".into()];
    pad.drill = Some(DrillDef {
        diameter: 1.0,
        shape: String::new(),
        slot: None,
    });
    board.footprints.push(part);
    board
}

/// Whether the pour's fill holds copper at (x, y) mm.
fn copper_at(board: &PcbBoard, x: f64, y: f64) -> bool {
    let at = PointNm::from_mm(Point::new(x, y), "test").unwrap();
    zone_fills(board)
        .of(0)
        .expect("the pour is filled")
        .pieces
        .iter()
        .any(|piece| piece.contains_point(at))
}

/// The drill's edge is 0.5 mm out, its clearance 0.7 mm: bare over the
/// hole and 0.6 mm out along the first spoke's line (+x), copper 0.8 mm
/// out between two spokes' lines (45 degrees), where an air gap round the
/// hole would still be.
fn assert_drill_cleared(board: &PcbBoard, what: &str) {
    assert!(!copper_at(board, 5.0, 5.0), "{what}: over the hole");
    assert!(!copper_at(board, 5.6, 5.0), "{what}: on the spoke line");
    assert!(copper_at(board, 5.57, 5.57), "{what}: past the clearance");
}

/// A plated hole in a pad of no size, as imported boards carry them. With no net, the
/// pour cleared only its centre by the clearance and ran to the drill's
/// edge; on the pour's net it joined the hole, or relieved a land that is
/// not there. Now the drill is cleared on every layer either way.
#[test]
fn a_plated_pad_of_no_size_has_its_drill_cleared() {
    for layer in ["TopCopper", "Inner1Copper", "BottomCopper"] {
        for net in [0, 1] {
            for relief in [false, true] {
                let board = board(layer, relief, 0.0, net);
                assert_drill_cleared(&board, &format!("{layer} net {net} relief {relief}"));
            }
        }
    }
}

/// A removed inner ring leaves only the plated barrel on that layer: the
/// pour clears its drill there and neither joins it nor relieves it. The
/// outer layers keep their land, relieved through spokes as before.
#[test]
fn a_removed_ring_layer_has_its_drill_cleared_and_no_spokes() {
    for relief in [false, true] {
        let mut board = board("Inner1Copper", relief, 1.6, 1);
        board.footprints[0].pads[0].removed_rings = vec!["Inner1Copper".into()];
        assert_drill_cleared(&board, &format!("relief {relief}"));
    }
    let mut top = board("TopCopper", true, 1.6, 1);
    top.footprints[0].pads[0].removed_rings = vec!["Inner1Copper".into()];
    assert_relieved(&top, "the top keeps its land");
}

/// A 1.6 mm land, its air gap out to 1.3 mm: a spoke along +x holds
/// copper 1.1 mm out, the gap is bare 1.1 mm out between two spokes (45
/// degrees).
fn assert_relieved(board: &PcbBoard, what: &str) {
    assert!(copper_at(board, 6.1, 5.0), "{what}: on the spoke");
    assert!(!copper_at(board, 5.78, 5.78), "{what}: in the air gap");
}

/// A plated pad with a land on the layer is relieved as before. With
/// per-layer sizes of 1.6 mm outside and none inside, the outer land is
/// relieved and the inner drill cleared, whether the pad's own size is a
/// land (1.6 mm) or none (0): a land through its per-layer size alone
/// counts as a land.
#[test]
fn a_pad_with_a_land_is_relieved_as_before() {
    for layer in ["TopCopper", "Inner1Copper"] {
        assert_relieved(&board(layer, true, 1.6, 1), layer);
    }
    let sized = |layer: &str, own: f64| {
        let mut board = board(layer, true, own, 1);
        board.footprints[0].pads[0].layer_sizes = Some(LayerSizes::TopMiddleBottom {
            top: Point::new(1.6, 1.6),
            middle: Point::new(0.0, 0.0),
            bottom: Point::new(1.6, 1.6),
        });
        board
    };
    for own in [1.6, 0.0] {
        assert_relieved(
            &sized("TopCopper", own),
            &format!("own {own}: a land on top"),
        );
        assert_drill_cleared(
            &sized("Inner1Copper", own),
            &format!("own {own}: no land inside"),
        );
    }
}

/// A round pad of no size draws no copper even when it still carries a
/// custom outline from an earlier shape: only a custom pad draws its
/// outline (`pad_shape`). Its drill is cleared as for any pad of no size.
#[test]
fn a_round_pad_of_no_size_with_a_stale_outline_has_its_drill_cleared() {
    for layer in ["TopCopper", "Inner1Copper"] {
        let mut board = board(layer, true, 0.0, 1);
        board.footprints[0].pads[0].custom_outline = vec![
            Point::new(-0.8, -0.8),
            Point::new(0.8, -0.8),
            Point::new(0.8, 0.8),
            Point::new(-0.8, 0.8),
        ];
        assert_drill_cleared(&board, layer);
    }
}

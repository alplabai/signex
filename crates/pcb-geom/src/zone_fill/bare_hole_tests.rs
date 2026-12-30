//! #4416: a pour clears the drill of every unplated hole by its clearance,
//! on every copper layer and for every net: pads with or without copper
//! listed, and the board sketch's mounting holes. A plated hole is
//! unchanged.

use signex_types::pcb::{DrillDef, PadType, PcbBoard, Point, Zone};
use signex_types::pcb_drill_slot::DrillSlot;
use signex_types::pcb_sketch::{BoardSketch, PcbHole};
use signex_types::zone_pour::POUR_FILL;
use uuid::Uuid;

use crate::drill_slot::pad_hole_shape;
use crate::tool_fixture::{empty_board, pad_part, zone};
use crate::units::PointNm;
use crate::zone_fill::zone_fills;

/// A net-1 pour 0.2 mm clear over (0,0)..(10,10) on `layer`, and a part at
/// (5,5) whose one pad is a 1 mm drill of `kind`, listing `layers`.
fn board(layer: &str, kind: PadType, layers: &[&str], net: u32) -> PcbBoard {
    let mut board = empty_board();
    board.zones.push(Zone {
        clearance: 0.2,
        layer: layer.into(),
        ..zone(1, 1, POUR_FILL, (0.0, 0.0, 10.0, 10.0))
    });
    let mut part = pad_part(10, (5.0, 5.0), 1.0, net);
    let pad = &mut part.pads[0];
    pad.pad_type = kind;
    pad.layers = layers.iter().map(|l| l.to_string()).collect();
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

/// The drill's edge is 0.5 mm from its centre, the clearance ends 0.7 mm
/// out: bare at the centre and 0.65 mm out, copper 0.8 mm out. Before
/// #4416 the pour ran over the hole on every layer but the part's own side.
#[test]
fn a_pour_clears_a_bare_unplated_hole_by_its_clearance_on_every_layer() {
    for layer in ["TopCopper", "Inner1Copper", "BottomCopper"] {
        let board = board(layer, PadType::NpThru, &[], 0);
        assert!(!copper_at(&board, 5.0, 5.0), "{layer}: over the hole");
        assert!(!copper_at(&board, 5.65, 5.0), "{layer}: in the clearance");
        assert!(copper_at(&board, 5.8, 5.0), "{layer}: past the clearance");
    }
}

/// A mounting hole on the pour's own net (a GND hole under a GND pour) is
/// still cleared: a hole is no copper for the pour to join.
#[test]
fn a_bare_hole_of_the_pours_net_is_still_cleared() {
    for layer in ["TopCopper", "BottomCopper"] {
        let board = board(layer, PadType::NpThru, &[], 1);
        assert!(!copper_at(&board, 5.0, 5.0), "{layer}: over the hole");
        assert!(!copper_at(&board, 5.65, 5.0), "{layer}: in the clearance");
        assert!(copper_at(&board, 5.8, 5.0), "{layer}: past the clearance");
    }
}

/// The part's own side still clears the bare hole's pad, wider than its
/// drill: a 2 mm pad (1.2 mm with its clearance) over a 1 mm drill (0.7
/// mm), so 1.1 mm out is bare on top and copper below.
#[test]
fn the_parts_side_still_clears_the_pad_of_a_bare_hole() {
    let wide = |layer: &str| {
        let mut board = board(layer, PadType::NpThru, &[], 0);
        board.footprints[0].pads[0].size = Point::new(2.0, 2.0);
        board
    };
    assert!(!copper_at(&wide("TopCopper"), 6.1, 5.0), "the pad's side");
    assert!(copper_at(&wide("BottomCopper"), 6.1, 5.0), "the drill only");
}

/// A slot cuts by its own shape, not by a disc of its width: a 3 mm slot
/// along x reaches 1.5 mm out, its clearance 1.7 mm. Read on the far side,
/// where the drill alone blocks.
#[test]
fn a_bare_slot_is_cleared_along_its_length() {
    let mut board = board("BottomCopper", PadType::NpThru, &[], 0);
    let pad = &mut board.footprints[0].pads[0];
    pad.size = Point::new(3.0, 1.0);
    pad.drill = Some(DrillDef {
        diameter: 1.0,
        shape: "oval".into(),
        slot: Some(DrillSlot {
            length: 3.0,
            rotation: 0.0,
        }),
    });
    assert!(!copper_at(&board, 6.6, 5.0), "along the slot");
    assert!(copper_at(&board, 6.8, 5.0), "past its end");
    assert!(copper_at(&board, 5.0, 5.8), "beside it");
}

/// An unplated hole that lists a copper layer is cleared there as copper,
/// as before, and a plated hole of the pour's net is joined: the pour runs
/// over it.
#[test]
fn copper_of_holes_is_cleared_as_before() {
    let listed = board("TopCopper", PadType::NpThru, &["TopCopper"], 0);
    assert!(!copper_at(&listed, 5.0, 5.0));
    assert!(copper_at(&listed, 5.8, 5.0));
    let plated = board(
        "TopCopper",
        PadType::Thru,
        &["TopCopper", "BottomCopper"],
        1,
    );
    assert!(
        copper_at(&plated, 5.0, 5.0),
        "a plated pad of the net is joined"
    );
}

/// An unplated pad that lists the top and bottom copper still has a hole
/// through the inner layers: an inner pour clears its drill. Before, it
/// ran over the hole.
#[test]
fn an_inner_pour_clears_an_unplated_pad_that_lists_the_outer_layers() {
    let outer = ["TopCopper", "BottomCopper"];
    let board = board("Inner1Copper", PadType::NpThru, &outer, 0);
    assert!(!copper_at(&board, 5.0, 5.0), "over the hole");
    assert!(!copper_at(&board, 5.65, 5.0), "in the clearance");
    assert!(copper_at(&board, 5.8, 5.0), "past the clearance");
}

/// A 2.2 mm drill in a 1 mm pad: the pour clears the drill (1.3 mm out
/// with its clearance), not only the pad (0.7 mm out), on the pad's own
/// layer too.
#[test]
fn a_drill_wider_than_its_unplated_pad_is_cleared() {
    let outer = ["TopCopper", "BottomCopper"];
    for layer in ["TopCopper", "Inner1Copper"] {
        let mut board = board(layer, PadType::NpThru, &outer, 0);
        board.footprints[0].pads[0].drill = Some(DrillDef {
            diameter: 2.2,
            shape: String::new(),
            slot: None,
        });
        assert!(!copper_at(&board, 5.0, 5.0), "{layer}: over the hole");
        assert!(!copper_at(&board, 6.2, 5.0), "{layer}: in the clearance");
        assert!(copper_at(&board, 6.4, 5.0), "{layer}: past the clearance");
    }
}

/// An unplated pad of the pour's own net lists copper the pour may join,
/// but its drill is a hole: the pour clears it. Before, it ran over it.
#[test]
fn an_unplated_pad_of_the_pours_net_has_its_drill_cleared() {
    let outer = ["TopCopper", "BottomCopper"];
    for layer in ["TopCopper", "Inner1Copper"] {
        let board = board(layer, PadType::NpThru, &outer, 1);
        assert!(!copper_at(&board, 5.0, 5.0), "{layer}: over the hole");
        assert!(!copper_at(&board, 5.65, 5.0), "{layer}: in the clearance");
        assert!(copper_at(&board, 5.8, 5.0), "{layer}: past the clearance");
    }
}

/// The corpus pad: an unplated oval 2.2 mm drill in a 1.6 x 1.0 mm pad
/// listing both outer layers. A pour on the bottom and on an inner layer
/// clears its drill, 1.1 mm out across the slot, by the clearance.
#[test]
fn the_corpus_unplated_pad_is_cleared_on_every_layer() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../signex-types/tests/corpus/pcb/pad-type-np-thru.snxpcb");
    let text = std::fs::read_to_string(path).expect("corpus file");
    let parsed = signex_types::format::SnxPcb::parse(&text).expect("board parses");
    let footprint = &parsed.board.footprints[0];
    let hole = pad_hole_shape(footprint, &footprint.pads[0]).expect("a hole");
    let bounds = hole.expect("a drill").aabb();
    let mid = |a: i64, b: i64| (a + b) as f64 / 2e6;
    let (x, y) = (
        mid(bounds.min.x, bounds.max.x),
        mid(bounds.min.y, bounds.max.y),
    );
    for layer in ["BottomCopper", "Inner1Copper"] {
        let mut board = parsed.board.clone();
        board.zones = vec![Zone {
            clearance: 0.2,
            layer: layer.into(),
            ..zone(1, 1, POUR_FILL, (x - 10.0, y - 10.0, x + 10.0, y + 10.0))
        }];
        assert!(!copper_at(&board, x, y), "{layer}: over the hole");
        assert!(!copper_at(&board, x, y + 1.25), "{layer}: in the clearance");
        assert!(
            copper_at(&board, x, y + 1.45),
            "{layer}: past the clearance"
        );
    }
}

/// A 20 x 20 mm pour 0.2 mm clear, and the board sketch's unplated 3.2 mm
/// mounting hole at its centre (10, 10).
fn sketch_holed(layer: &str) -> PcbBoard {
    let mut board = empty_board();
    board.zones.push(Zone {
        clearance: 0.2,
        layer: layer.into(),
        ..zone(1, 1, POUR_FILL, (0.0, 0.0, 20.0, 20.0))
    });
    board.sketch = Some(BoardSketch {
        holes: vec![PcbHole {
            uuid: Uuid::from_u128(4416),
            position: Point::new(10.0, 10.0),
            drill: 3.2,
            plated: false,
            net: None,
            unknown_columns: Default::default(),
        }],
        ..Default::default()
    });
    board
}

/// The drill reaches 1.6 mm out, its clearance 1.8 mm: no copper inside,
/// copper past it, on the top and an inner layer. Before, the pour ran
/// over the hole on every layer.
#[test]
fn a_pour_clears_a_sketch_mounting_hole_on_every_layer() {
    for layer in ["TopCopper", "Inner1Copper"] {
        let board = sketch_holed(layer);
        assert!(!copper_at(&board, 10.0, 10.0), "{layer}: over the hole");
        for (dx, dy) in [(1.75, 0.0), (0.0, -1.75), (-1.2, 1.2)] {
            let (x, y) = (10.0 + dx, 10.0 + dy);
            assert!(!copper_at(&board, x, y), "{layer}: at ({x}, {y})");
        }
        assert!(copper_at(&board, 11.9, 10.0), "{layer}: past the clearance");
    }
}

//! #3946: a snap from the parts placed once per board gives the same points,
//! in the same order, as a fresh scan of the board.

use std::collections::BTreeSet;

use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_layer::{CopperLayer, PcbLayer, TechnicalLayer};
use uuid::Uuid;

use super::super::snap::*;
use super::super::snap_points::{Points, candidates};

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

/// Twenty-four parts on a 6 x 4 grid 15 mm apart, turned by 0, 90, 37.5,
/// 180 or 270 degrees, every third one on the bottom. Each has a rectangle,
/// a round and an oval pad, the oval one through-hole, on nets 1 to 3, and
/// a silk line and circle. A top track and a region cross the grid.
fn board() -> PcbBoard {
    let turns = [0.0, 90.0, 37.5, 180.0, 270.0];
    let footprints: Vec<_> = (0..24u32)
        .map(|n| {
            let (x, y) = (10.0 + f64::from(n % 6) * 15.0, 10.0 + f64::from(n / 6) * 15.0);
            let bottom = n % 3 == 2;
            let pad = |k: u32, shape: &str, at: (f64, f64), kind: &str| {
                serde_json::json!({
                    "uuid": id(u128::from(1000 + n * 10 + k)), "number": k.to_string(),
                    "pad_type": kind, "shape": shape,
                    "position": {"x": at.0, "y": at.1}, "size": {"x": 1.2, "y": 0.8},
                    "rotation": f64::from(k) * 15.0,
                    "drill": if kind == "thru" { serde_json::json!({"diameter": 0.4}) }
                             else { serde_json::json!(null) },
                    "layers": if kind == "thru" { serde_json::json!(["TopCopper", "BottomCopper"]) }
                              else if bottom { serde_json::json!(["BottomCopper"]) }
                              else { serde_json::json!(["TopCopper"]) },
                    "net": {"number": 1 + (n + k) % 3, "name": format!("N{}", 1 + (n + k) % 3)}
                })
            };
            serde_json::json!({
                "uuid": id(u128::from(n) + 100), "reference": format!("U{n}"),
                "position": {"x": x, "y": y},
                "rotation": turns[n as usize % turns.len()],
                "layer": if bottom { "BottomCopper" } else { "TopCopper" },
                "pads": [
                    pad(1, "rect", (-2.0, 0.0), "smd"),
                    pad(2, "circle", (2.0, 0.5), "smd"),
                    pad(3, "oval", (0.0, 2.0), "thru")
                ],
                "graphics": [
                    {"graphic_type": "line", "layer": if bottom { "BottomSilkscreen" } else { "TopSilkscreen" },
                     "width": 0.1, "start": {"x": -3.0, "y": -2.0}, "end": {"x": 3.0, "y": -2.0}},
                    {"graphic_type": "circle", "layer": if bottom { "BottomSilkscreen" } else { "TopSilkscreen" },
                     "width": 0.1, "center": {"x": 0.0, "y": 0.0}, "radius": 3.5}
                ]
            })
        })
        .collect();
    serde_json::from_value(serde_json::json!({
        "uuid": id(1),
        "nets": [{"number": 0, "name": ""}, {"number": 1, "name": "N1"},
                 {"number": 2, "name": "N2"}, {"number": 3, "name": "N3"}],
        "outline": [{"x": 0.0, "y": 0.0}, {"x": 100.0, "y": 0.0},
                    {"x": 100.0, "y": 70.0}, {"x": 0.0, "y": 70.0}],
        "zones": [{"uuid": id(2), "layer": "TopCopper", "net": 1,
                   "outline": [{"x": 30.0, "y": 20.0}, {"x": 55.0, "y": 20.0},
                               {"x": 55.0, "y": 45.0}, {"x": 30.0, "y": 45.0}]}],
        "segments": [{"uuid": id(3), "start": {"x": 5.0, "y": 17.0}, "end": {"x": 95.0, "y": 33.0},
                      "width": 0.25, "layer": "TopCopper", "net": 2}],
        "footprints": footprints
    }))
    .unwrap()
}

/// Pointer places spread over the board, the same on every run.
fn places() -> Vec<Point> {
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % 10_000) as f64 / 100.0
    };
    (0..200).map(|_| Point::new(next(), next() * 0.7)).collect()
}

/// Every pair of a query and a place: candidates of both kinds, the object
/// snap and the axis snap, from a scan and from the placed parts.
fn assert_the_same(board: &PcbBoard, placed: &PlacedParts, query: &SnapQuery) {
    for at in places() {
        for points in [Points::All, Points::Fixed] {
            assert_eq!(
                candidates(board, None, query, at, points),
                candidates(board, Some(placed), query, at, points),
                "{points:?} at {at:?}"
            );
        }
        assert_eq!(
            object_snap_point(board, at, query),
            object_snap_point_in(board, Some(placed), at, query),
            "object snap at {at:?}"
        );
        assert_eq!(
            axis_snap(board, at, query, 5.0),
            axis_snap_in(board, Some(placed), at, query, 5.0),
            "axis snap at {at:?}"
        );
    }
}

#[test]
fn placed_parts_give_the_points_of_a_scan_in_its_order() {
    let board = board();
    let placed = PlacedParts::of(&board);
    assert!(placed.fits(&board));
    let all: BTreeSet<SnapObject> = SnapObject::ALL.into_iter().collect();
    let pads: BTreeSet<SnapObject> = [SnapObject::PadCenters, SnapObject::PadEdges]
        .into_iter()
        .collect();
    let none = BTreeSet::new();
    let skip: BTreeSet<Uuid> = [id(103), id(110), id(1053)].into_iter().collect();
    let hidden = [PcbLayer::Technical(TechnicalLayer::SilkscreenBottom)];
    let top = 1 << pcb_geom::layer_bit(CopperLayer::Top);
    let query = |objects, layers, skip, net, shown| SnapQuery {
        objects,
        layers,
        skip,
        radius_mm: 1.5,
        shown,
        net,
    };
    let only_top = ShownLayers {
        copper: top,
        hidden: &hidden,
        through_hidden: true,
        hidden_kinds: &[],
    };
    for q in [
        query(&all, SnapLayers::All, &none, None, ShownLayers::ALL),
        query(&all, SnapLayers::All, &skip, None, ShownLayers::ALL),
        query(&all, SnapLayers::All, &none, Some(2), ShownLayers::ALL),
        query(&all, SnapLayers::All, &none, None, only_top),
        query(
            &all,
            SnapLayers::Current(PcbLayer::Copper(CopperLayer::Bottom)),
            &none,
            None,
            ShownLayers::ALL,
        ),
        query(
            &all,
            SnapLayers::Current(PcbLayer::Technical(TechnicalLayer::SilkscreenTop)),
            &none,
            None,
            ShownLayers::ALL,
        ),
        query(&pads, SnapLayers::All, &skip, Some(1), ShownLayers::ALL),
    ] {
        assert_the_same(&board, &placed, &q);
    }
}

/// Parts placed from another board, a copy with one part moved, are not
/// used: the snap scans the board it is given.
#[test]
fn parts_of_another_board_are_not_used() {
    let board = board();
    let placed = PlacedParts::of(&board);
    let mut moved = board.clone();
    moved.footprints[0].position = Point::new(80.0, 60.0);
    assert!(!placed.fits(&moved));
    let all: BTreeSet<SnapObject> = SnapObject::ALL.into_iter().collect();
    let none = BTreeSet::new();
    let query = SnapQuery {
        objects: &all,
        layers: SnapLayers::All,
        skip: &none,
        radius_mm: 1.5,
        shown: ShownLayers::ALL,
        net: None,
    };
    let at = Point::new(80.2, 60.1);
    assert_eq!(
        object_snap_point_in(&moved, Some(&placed), at, &query),
        object_snap_point(&moved, at, &query)
    );
    assert_eq!(
        object_snap_point_in(&moved, Some(&placed), at, &query),
        Some(Point::new(80.0, 60.0)),
        "the moved part's origin"
    );
}

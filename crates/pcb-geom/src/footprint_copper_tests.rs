//! #2912: a footprint's own drawings on copper are copper in its frame,
//! of the net of the first own pad each touches.

use signex_types::pcb::{Footprint, FpGraphic, PcbBoard, Point};
use signex_types::zone_pour::POUR_FILL;
use uuid::Uuid;

use super::*;
use crate::obstacle::copper_obstacles;
use crate::tool_fixture::{empty_board, pad_part, track, zone};
use crate::units::PointNm;
use crate::{collect_copper, no_net_copper, zone_fills};

/// The uuid of the fixture part (its pad's is one more).
const PART: u128 = 100;

fn drawing(kind: &str, layer: &str) -> FpGraphic {
    FpGraphic {
        graphic_type: kind.into(),
        layer: layer.into(),
        width: 0.2,
        start: None,
        end: None,
        center: None,
        mid: None,
        radius: 0.0,
        points: Vec::new(),
        text: String::new(),
        font_size: 0.0,
        position: None,
        rotation: 0.0,
        fill: String::new(),
        text_style: Default::default(),
    }
}

/// A copper line of the footprint's frame from `a` to `b`.
fn line(layer: &str, a: (f64, f64), b: (f64, f64)) -> FpGraphic {
    FpGraphic {
        start: Some(Point::new(a.0, a.1)),
        end: Some(Point::new(b.0, b.1)),
        ..drawing("line", layer)
    }
}

/// The fixture part at `at`, one round 1 mm pad of `net` on its origin,
/// carrying `graphics`.
fn part(at: (f64, f64), net: u32, graphics: Vec<FpGraphic>) -> Footprint {
    let mut fp = pad_part(PART, at, 1.0, net);
    fp.graphics = graphics;
    fp
}

fn board_with(footprints: Vec<Footprint>) -> PcbBoard {
    let mut board = empty_board();
    board.footprints = footprints;
    board
}

fn at(x: f64, y: f64) -> PointNm {
    PointNm::from_mm(Point::new(x, y), "at").unwrap()
}

fn drawn(index: u32) -> ItemRef {
    ItemRef::FootprintGraphic {
        footprint: Uuid::from_u128(PART),
        index,
    }
}

/// An antenna feed starts on its pad: it is copper of the pad's net, so it
/// joins the netted copper list and not the list of no net.
#[test]
fn a_drawing_on_its_own_pad_takes_the_pads_net() {
    let feed = line("TopCopper", (0.0, 0.0), (5.0, 0.0));
    let board = board_with(vec![part((10.0, 10.0), 7, vec![feed])]);
    let copper: Vec<_> = collect_copper(&board)
        .into_iter()
        .filter(|c| c.item == drawn(0))
        .collect();
    assert!(!copper.is_empty());
    assert!(copper.iter().all(|c| c.net == 7 && c.pad_center.is_none()));
    assert!(copper.iter().any(|c| c.shape.contains(at(15.0, 10.0), 0)));
    assert!(no_net_copper(&board).iter().all(|c| c.item != drawn(0)));
}

/// A logo that touches no pad is copper of no net.
#[test]
fn a_drawing_off_its_pads_is_copper_of_no_net() {
    let logo = line("TopCopper", (2.0, 2.0), (4.0, 2.0));
    let board = board_with(vec![part((0.0, 0.0), 7, vec![logo])]);
    assert!(collect_copper(&board).iter().all(|c| c.item != drawn(0)));
    let none: Vec<_> = no_net_copper(&board)
        .into_iter()
        .filter(|c| c.item == drawn(0))
        .collect();
    assert!(!none.is_empty());
    assert!(none.iter().all(|c| c.net == 0));
}

/// A drawing is placed like the pads: turned with the part, and mirrored
/// on the bottom side, where its layer was flipped with the part.
#[test]
fn a_drawing_turns_and_flips_with_its_footprint() {
    let mut turned = part(
        (10.0, 0.0),
        0,
        vec![line("TopCopper", (2.0, 0.0), (3.0, 0.0))],
    );
    turned.rotation = 90.0;
    let shapes = footprint_graphic_copper(&turned, &turned.graphics[0]).unwrap();
    assert!(shapes.iter().any(|s| s.contains(at(10.0, 2.5), 0)));

    let mut bottom = part(
        (10.0, 0.0),
        0,
        vec![line("TopCopper", (2.0, 0.0), (3.0, 0.0))],
    );
    crate::flip_footprint(&mut bottom, &Default::default());
    assert_eq!(bottom.graphics[0].layer, "BottomCopper");
    let drawings = footprint_copper_drawings(&bottom);
    assert_eq!(drawings.len(), 1);
    let bottom_bit = 1 << crate::layer_bit(signex_types::pcb_layer::CopperLayer::Bottom);
    assert_eq!(drawings[0].layers, bottom_bit);
    assert!(
        drawings[0]
            .shapes
            .iter()
            .any(|s| s.contains(at(7.5, 0.0), 0))
    );
    assert!(
        !drawings[0]
            .shapes
            .iter()
            .any(|s| s.contains(at(12.5, 0.0), 0))
    );
}

/// A solid rectangle is copper over its area, as the Gerber fills it; an
/// outline only along its stroke. A drawing off copper is none.
#[test]
fn a_solid_drawing_is_copper_over_its_area() {
    let mut rect = FpGraphic {
        start: Some(Point::new(2.0, 2.0)),
        end: Some(Point::new(6.0, 6.0)),
        ..drawing("rect", "TopCopper")
    };
    let outline = part((0.0, 0.0), 0, vec![rect.clone()]);
    let shapes = footprint_graphic_copper(&outline, &rect).unwrap();
    assert!(!shapes.iter().any(|s| s.contains(at(4.0, 4.0), 0)));
    rect.fill = "solid".into();
    let shapes = footprint_graphic_copper(&outline, &rect).unwrap();
    assert!(shapes.iter().any(|s| s.contains(at(4.0, 4.0), 0)));

    let silk = part(
        (0.0, 0.0),
        0,
        vec![line("TopSilkscreen", (0.0, 0.0), (5.0, 0.0))],
    );
    assert!(footprint_copper_drawings(&silk).is_empty());
}

/// A copper text is copper along its glyphs; a kind this build does not
/// know gives none and is left out whole.
#[test]
fn a_copper_text_is_its_glyphs_and_an_unknown_kind_none() {
    let text = FpGraphic {
        text: "ANT".into(),
        font_size: 1.0,
        position: Some(Point::new(0.0, 3.0)),
        ..drawing("text", "TopCopper")
    };
    let fp = part(
        (0.0, 0.0),
        0,
        vec![text.clone(), drawing("bezier", "TopCopper")],
    );
    assert!(!footprint_graphic_copper(&fp, &text).unwrap().is_empty());
    assert_eq!(
        footprint_graphic_copper(&fp, &fp.graphics[1]),
        Err(crate::DrawnCopperFault::UnknownKind)
    );
    let drawings = footprint_copper_drawings(&fp);
    assert_eq!(drawings.iter().map(|d| d.index).collect::<Vec<_>>(), [0]);
    assert_eq!(
        footprint_copper_faults(&fp),
        [(1, crate::DrawnCopperFault::UnknownKind)]
    );
}

/// A pour of another net keeps its clearance from a footprint's copper
/// drawing; a pour of the drawing's own net runs over it.
#[test]
fn a_pour_clears_a_drawing_of_another_net_only() {
    let feed = line("TopCopper", (0.0, 0.0), (5.0, 0.0));
    let filled = |pour_net: u32, x: f64, y: f64| {
        let mut board = board_with(vec![part((0.0, 0.0), 1, vec![feed.clone()])]);
        let mut pour = zone(9, pour_net, POUR_FILL, (-10.0, -10.0, 10.0, 10.0));
        pour.clearance = 0.5;
        board.zones.push(pour);
        let fills = zone_fills(&board);
        let pieces = &fills.of(0).expect("the pour is filled").pieces;
        pieces.iter().any(|piece| piece.contains_point(at(x, y)))
    };
    assert!(!filled(2, 3.0, 0.0), "not on the drawing");
    assert!(!filled(2, 3.0, 0.5), "not within the clearance");
    assert!(filled(2, 3.0, 2.0), "filled beyond it");
    assert!(filled(1, 3.0, 0.0), "its own net's pour runs over it");
}

/// The router's obstacles and the copper index hold the drawing with its
/// net, so new copper of another net keeps clear and the check finds it.
#[test]
fn obstacles_and_the_copper_index_hold_the_drawing() {
    let feed = line("TopCopper", (0.0, 0.0), (5.0, 0.0));
    let mut board = board_with(vec![part((0.0, 0.0), 1, vec![feed])]);
    board.segments.push(track(50, (3.0, -5.0), (3.0, -4.0), 2));
    let obstacles = copper_obstacles(&board);
    let mine: Vec<_> = obstacles.iter().filter(|o| o.item == drawn(0)).collect();
    assert!(!mine.is_empty());
    assert!(mine.iter().all(|o| o.net == 1));
    let index = crate::BoardIndex::build(&board);
    assert!(index.items().any(|i| i.item == drawn(0)));
    let selectable = crate::BoardIndex::build_selectable(&board);
    assert!(selectable.items().all(|i| i.item != drawn(0)));
}

/// An [`ItemRef::FootprintGraphic`] reads back the drawing it names.
#[test]
fn the_identity_names_the_drawing_and_its_net() {
    let feed = line("TopCopper", (0.0, 0.0), (5.0, 0.0));
    let board = board_with(vec![part((0.0, 0.0), 3, vec![feed])]);
    let found = footprint_copper_drawing(&board, Uuid::from_u128(PART), 0).unwrap();
    assert_eq!((found.index, found.net), (0, 3));
    assert!(footprint_copper_drawing(&board, Uuid::from_u128(PART), 1).is_none());
    assert_eq!(crate::item_net(&board, drawn(0)), Some(3));
    assert_eq!(drawn(0).owner_footprint(), Some(Uuid::from_u128(PART)));
    assert!(drawn(0).is_multi_part());
}

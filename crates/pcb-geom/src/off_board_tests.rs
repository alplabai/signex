//! A part is off the board when its body, not only its origin, reaches
//! outside the outline.

use signex_types::pcb::{Footprint, FpGraphic, PcbBoard, Point};
use uuid::Uuid;

use super::*;

/// A 4 x 2 mm courtyard centred on the footprint origin.
fn courtyard() -> FpGraphic {
    FpGraphic {
        graphic_type: "poly".into(),
        layer: "TopCourtyard".into(),
        width: 0.05,
        start: None,
        end: None,
        center: None,
        mid: None,
        radius: 0.0,
        points: vec![
            Point::new(-2.0, -1.0),
            Point::new(2.0, -1.0),
            Point::new(2.0, 1.0),
            Point::new(-2.0, 1.0),
        ],
        text: String::new(),
        font_size: 0.0,
        position: None,
        rotation: 0.0,
        fill: String::new(),
        text_style: Default::default(),
    }
}

fn part(n: u128, x: f64, y: f64) -> Footprint {
    Footprint {
        uuid: Uuid::from_u128(n),
        reference: format!("U{n}"),
        value: String::new(),
        footprint_id: String::new(),
        position: Point::new(x, y),
        rotation: 0.0,
        layer: "TopCopper".into(),
        locked: false,
        pads: Vec::new(),
        graphics: vec![courtyard()],
        properties: Vec::new(),
        cutouts: Vec::new(),
        keepouts: Vec::new(),
        schematic_link: None,
        library_ref: None,
        component: Default::default(),
        unknown: Default::default(),
        unknown_columns: Default::default(),
    }
}

/// A U-shaped 30 x 20 mm board: a 10 mm wide notch from the top edge
/// down to y = 10, between x = 10 and x = 20.
fn notched(footprints: Vec<Footprint>) -> PcbBoard {
    PcbBoard {
        sketch: None,
        stackup: None,
        rooms: Vec::new(),
        options: Default::default(),
        uuid: Uuid::nil(),
        version: 1,
        generator: String::new(),
        thickness: 1.6,
        layers: Vec::new(),
        setup: None,
        nets: Vec::new(),
        footprints,
        segments: Vec::new(),
        vias: Vec::new(),
        zones: Vec::new(),
        graphics: Vec::new(),
        texts: Vec::new(),
        free: Default::default(),
        unknown: Default::default(),
        outline: [
            (0.0, 0.0),
            (30.0, 0.0),
            (30.0, 20.0),
            (20.0, 20.0),
            (20.0, 10.0),
            (10.0, 10.0),
            (10.0, 20.0),
            (0.0, 20.0),
        ]
        .into_iter()
        .map(|(x, y)| Point::new(x, y))
        .collect(),
    }
}

#[test]
fn a_body_over_the_edge_is_off_by_its_overhang() {
    // Centred at x = 29: its courtyard reaches x = 31, 1 mm past the edge.
    let board = notched(vec![part(1, 5.0, 5.0), part(2, 29.0, 5.0)]);
    let found = parts_off_board(&board).expect("an outline");
    assert_eq!(
        found.parts,
        [OffBoardPart {
            footprint: Uuid::from_u128(2),
            overhang_nm: 1_000_000,
        }]
    );
    assert_eq!(off_board_footprints(&board), Some(vec![Uuid::from_u128(2)]));
}

/// Every corner of the courtyard lies on the board, but its top edge
/// crosses the notch.
#[test]
fn a_body_whose_edge_crosses_a_notch_is_off_with_no_overhang() {
    let mut wide = part(1, 15.0, 9.5);
    wide.graphics[0].points = vec![
        Point::new(-7.0, -1.0),
        Point::new(7.0, -1.0),
        Point::new(7.0, 1.0),
        Point::new(-7.0, 1.0),
    ];
    let board = notched(vec![wide]);
    let found = parts_off_board(&board).expect("an outline");
    assert_eq!(found.parts.len(), 1, "{found:?}");
    assert_eq!(found.parts[0].overhang_nm, 0);
}

/// The overlay runs only for a concave outline: a convex one holds a body
/// whose corners it holds, and answers the same without it.
#[test]
fn a_convex_outline_takes_the_corner_test_alone() {
    let ring = |points: &[(i64, i64)]| -> Vec<PointNm> {
        points.iter().map(|&(x, y)| PointNm::new(x, y)).collect()
    };
    assert!(is_convex(&ring(&[(0, 0), (10, 0), (10, 10), (0, 10)])));
    // A straight corner on an edge keeps it convex.
    assert!(is_convex(&ring(&[
        (0, 0),
        (5, 0),
        (10, 0),
        (10, 10),
        (0, 10)
    ])));
    let notch = notched(Vec::new());
    let outer = board_outline_polygon(&notch)
        .expect("an outline")
        .expect("converts");
    assert!(!is_convex(&outer.outer));
    // The same part on a 30 x 20 mm square board: inside, on the cheap path.
    let mut square = notched(vec![part(1, 15.0, 9.5)]);
    square.outline = [(0.0, 0.0), (30.0, 0.0), (30.0, 20.0), (0.0, 20.0)]
        .into_iter()
        .map(|(x, y)| Point::new(x, y))
        .collect();
    let outline = board_outline_polygon(&square)
        .expect("an outline")
        .expect("converts");
    assert_eq!(body_overhang(&outline, &square.footprints[0]), Ok(None));
    assert_eq!(off_board_footprints(&square), Some(Vec::new()));
}

/// An outline point that does not convert checks no part, and says why.
#[test]
fn an_outline_that_does_not_convert_checks_no_part() {
    let mut board = notched(vec![part(1, 29.0, 5.0)]);
    board.outline[3] = Point::new(f64::NAN, 20.0);
    let found = parts_off_board(&board).expect("an outline");
    assert!(found.outline_error.is_some());
    assert!(found.parts.is_empty() && found.unmeasured.is_empty());
    assert_eq!(off_board_footprints(&board), None);
}

/// A part whose body does not convert is counted off the board, and named
/// as unmeasured.
#[test]
fn a_body_that_does_not_convert_counts_off_the_board() {
    let mut broken = part(1, 5.0, 5.0);
    broken.position = Point::new(f64::NAN, 5.0);
    let board = notched(vec![broken]);
    let found = parts_off_board(&board).expect("an outline");
    assert!(found.parts.is_empty());
    assert_eq!(found.unmeasured.len(), 1);
    assert_eq!(off_board_footprints(&board), Some(vec![Uuid::from_u128(1)]));
}

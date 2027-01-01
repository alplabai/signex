//! #3201: a placed part's cutouts and pockets on the board.

use uuid::Uuid;

use super::*;
use crate::pcb_sketch::BoardSketch;
use crate::sketch::attr::PocketSide;

fn square() -> Vec<Point> {
    [(1.0, 1.0), (3.0, 1.0), (3.0, 2.0), (1.0, 2.0)]
        .into_iter()
        .map(|(x, y)| Point::new(x, y))
        .collect()
}

fn pocket(side: PocketSide) -> PcbCutout {
    PcbCutout {
        uuid: Uuid::from_u128(7),
        boundary: square(),
        edge_radius: 0.25,
        through: false,
        depth: Some(0.6),
        side,
    }
}

fn footprint(position: Point, rotation: f64, layer: &str) -> Footprint {
    Footprint {
        uuid: Uuid::from_u128(1),
        reference: "J1".into(),
        value: String::new(),
        footprint_id: String::new(),
        position,
        rotation,
        layer: layer.into(),
        locked: false,
        pads: Vec::new(),
        graphics: Vec::new(),
        cutouts: vec![pocket(PocketSide::Top)],
        keepouts: Vec::new(),
        properties: Vec::new(),
        schematic_link: None,
        library_ref: None,
        component: Default::default(),
        unknown: Default::default(),
        unknown_columns: Default::default(),
    }
}

fn close(a: &[Point], b: &[(f64, f64)]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(p, &(x, y))| (p.x - x).abs() < 1e-9 && (p.y - y).abs() < 1e-9)
}

#[test]
fn a_top_side_pocket_moves_and_turns_with_its_part() {
    let fp = footprint(Point::new(10.0, 20.0), 90.0, "TopCopper");
    let placed: Vec<PcbCutout> = fp.placed_cutouts().collect();
    assert_eq!(placed.len(), 1);
    // (x, y) turned a quarter counter-clockwise is (-y, x).
    let want = [(9.0, 21.0), (9.0, 23.0), (8.0, 23.0), (8.0, 21.0)];
    assert!(
        close(&placed[0].boundary, &want),
        "{:?}",
        placed[0].boundary
    );
    let PcbCutout {
        uuid,
        edge_radius,
        through,
        depth,
        side,
        ..
    } = placed[0].clone();
    assert_eq!(
        (uuid, edge_radius, through, depth, side),
        (Uuid::from_u128(7), 0.25, false, Some(0.6), PocketSide::Top)
    );
}

#[test]
fn a_bottom_side_pocket_is_mirrored_with_its_winding_kept() {
    let fp = footprint(Point::new(10.0, 20.0), 0.0, "BottomCopper");
    let placed: Vec<PcbCutout> = fp.placed_cutouts().collect();
    // Mirrored in x, then listed in reverse so the winding stays.
    let want = [(9.0, 22.0), (7.0, 22.0), (7.0, 21.0), (9.0, 21.0)];
    assert!(
        close(&placed[0].boundary, &want),
        "{:?}",
        placed[0].boundary
    );
}

#[test]
fn the_board_lists_sketch_cutouts_then_footprint_cutouts() {
    let mut board: PcbBoard =
        serde_json::from_value(serde_json::json!({ "uuid": Uuid::nil(), "setup": null })).unwrap();
    assert!(board.cutouts().is_empty());
    assert!(!board.has_footprint_cutouts());
    let sketch_cutout = PcbCutout {
        uuid: Uuid::from_u128(9),
        through: true,
        depth: None,
        ..pocket(PocketSide::Top)
    };
    board.sketch = Some(BoardSketch {
        cutouts: vec![sketch_cutout.clone()],
        ..BoardSketch::default()
    });
    board
        .footprints
        .push(footprint(Point::new(5.0, 0.0), 0.0, "TopCopper"));
    assert!(board.has_footprint_cutouts());
    let all = board.cutouts();
    assert_eq!(all.len(), 2);
    assert_eq!(*all[0], sketch_cutout);
    let want = [(6.0, 1.0), (8.0, 1.0), (8.0, 2.0), (6.0, 2.0)];
    assert!(close(&all[1].boundary, &want), "{:?}", all[1].boundary);
}

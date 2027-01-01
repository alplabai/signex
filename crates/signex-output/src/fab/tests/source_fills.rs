//! #4540: a pour that holds its source file's fill is written with that
//! copper as it is, and the notes say how many such pours the files hold,
//! beside the zones not filled.

use signex_types::pcb::{PcbBoard, Point, Zone};
use signex_types::zone_pour::POUR_FILL;
use signex_types::zone_source_fill::SourceFillPiece;
use uuid::Uuid;

use super::fixture::fixture_board;
use super::{FabExtras, FabNote, FabOptions, file, zone};
use crate::fab::generate;

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Point> {
    vec![
        Point::new(x0, y0),
        Point::new(x1, y0),
        Point::new(x1, y1),
        Point::new(x0, y1),
    ]
}

/// A bottom pour over (0,0)..(8,8) whose stored copper is (1,1)..(3,3).
fn marked(n: u128) -> Zone {
    Zone {
        uuid: Uuid::from_u128(n),
        fill_type: POUR_FILL.into(),
        outline: rect(0.0, 0.0, 8.0, 8.0),
        source_fill: Some(vec![SourceFillPiece {
            outline: rect(1.0, 1.0, 3.0, 3.0),
            holes: Vec::new(),
        }]),
        ..zone("BottomCopper")
    }
}

fn written(board: &PcbBoard) -> super::FabSet {
    generate(board, &FabExtras::of_board(board), &FabOptions::all("fab")).expect("generates")
}

#[test]
fn a_marked_pour_is_written_with_its_stored_copper_and_noted() {
    let mut board = fixture_board();
    board.zones.push(marked(81));
    let set = written(&board);
    assert_eq!(set.notes, vec![FabNote::SourceFills { count: 1 }]);
    let bottom = file(&set, "fab-copper-l2-bottom.gbr").expect("bottom copper");
    assert!(bottom.contains("G36*"), "{bottom}");
    for corner in ["X1000000Y-1000000", "X3000000Y-3000000"] {
        assert!(bottom.contains(corner), "{corner}: {bottom}");
    }
    assert!(!bottom.contains("X8000000Y-8000000"), "not the outline");
}

/// The note follows the zones not filled, and counts only the marked pours
/// that fill: an unfilled one is a zone not filled.
#[test]
fn the_note_counts_the_marked_pours_that_fill_after_the_zones_not_filled() {
    let mut board = fixture_board();
    board.zones.push(marked(81));
    board.zones.push(marked(82));
    board.zones.push(Zone {
        unfilled: true,
        ..marked(83)
    });
    assert_eq!(
        written(&board).notes,
        vec![
            FabNote::ZonesNotFilled { count: 1 },
            FabNote::SourceFills { count: 2 },
        ]
    );
    let poured: Vec<Zone> = (board.zones.iter().cloned())
        .map(|zone| Zone {
            source_fill: None,
            unfilled: false,
            ..zone
        })
        .collect();
    board.zones = poured;
    assert!(written(&board).notes.is_empty());
}

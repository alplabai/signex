//! #2575: a Square or Flat track, arc or board line is written as the
//! copper it is drawn and checked with: each square-ended piece a filled
//! rectangle of its net, each bend a round-pen dot. A Round one keeps its
//! one round-pen stroke, byte for byte.

use pcb_geom::PointNm;
use signex_types::pcb::{BoardGraphic, PcbBoard};
use signex_types::pcb_arc::TrackArc;
use signex_types::pcb_end_cap::EndCap;
use signex_types::pcb_layer::CopperLayer;
use uuid::Uuid;

use super::fixture::{fixture_board, p};
use crate::fab::collect;
use crate::fab::layers::{CopperStack, FabLayer};
use crate::fab::marks::Mark;
use crate::fab::notes::Tally;
use crate::fab::{FabExtras, FabOptions, generate};

/// The marks on `layer`'s image.
fn marks(board: &PcbBoard, layer: FabLayer) -> Vec<Mark> {
    let extras = FabExtras::default();
    let stack = CopperStack::of(board, collect::used_copper(board, &extras).into_iter());
    let mut tally = Tally::default();
    let mut images = collect::collect(board, &extras, &stack, &mut tally);
    assert_eq!(tally.skipped, 0);
    images.remove(&layer).unwrap_or_default()
}

fn top() -> FabLayer {
    FabLayer::Copper(CopperLayer::Top)
}

/// The fixture with its one track ending in `cap`.
fn with_track_cap(cap: EndCap) -> PcbBoard {
    let mut board = fixture_board();
    board.segments[0].attributes.end_cap = cap;
    board
}

/// The x span of every region on the top copper, in nm.
fn region_spans(board: &PcbBoard) -> Vec<(i64, i64)> {
    marks(board, top())
        .into_iter()
        .filter_map(|mark| match mark {
            Mark::Region { outline, .. } => {
                let xs = outline.iter().map(|q: &PointNm| q.x);
                Some((xs.clone().min()?, xs.max()?))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_square_or_flat_track_is_a_rectangle_of_its_net() {
    let round = marks(&with_track_cap(EndCap::Round), top());
    assert!(!round.iter().any(|m| matches!(m, Mark::Region { .. })));

    let square = marks(&with_track_cap(EndCap::Square), top());
    let region = square
        .iter()
        .find_map(|mark| match mark {
            Mark::Region { attributes, .. } => Some(attributes),
            _ => None,
        })
        .expect("the track is a region");
    assert_eq!(region.net.as_deref(), Some("VCC"));
    assert_eq!(
        square.len(),
        round.len(),
        "one mark for the track either way"
    );

    // The track runs 6 to 15 mm, 0.25 mm wide: a square end reaches
    // 0.125 mm past each end, a flat one stops there.
    let span = |cap| region_spans(&with_track_cap(cap))[0];
    let (square, flat) = (span(EndCap::Square), span(EndCap::Flat));
    assert_eq!(square.1 - square.0, 9_250_000);
    assert_eq!(flat.1 - flat.0, 9_000_000);
}

#[test]
fn a_flat_arc_is_regions_with_dots_at_its_bends() {
    let mut board = fixture_board();
    board.free.arcs.push(TrackArc {
        uuid: Uuid::from_u128(90),
        start: p(20.0, 5.0),
        mid: p(22.0, 7.0),
        end: p(24.0, 5.0),
        width: 0.3,
        layer: "TopCopper".into(),
        net: 1,
        locked: false,
        end_cap: EndCap::Flat,
    });
    let marks = marks(&board, top());
    let regions = marks
        .iter()
        .filter(|m| matches!(m, Mark::Region { attributes, .. } if attributes.net.as_deref() == Some("GND")))
        .count();
    assert!(regions > 1, "one region per chord");
}

#[test]
fn a_square_board_line_is_a_region_in_the_gerber() {
    let regions = |cap: EndCap| {
        let mut board = fixture_board();
        board.graphics.push(BoardGraphic {
            uuid: Uuid::from_u128(91),
            graphic_type: "line".into(),
            layer: "TopCopper".into(),
            width: 0.2,
            start: Some(p(1.0, 1.0)),
            end: Some(p(4.0, 1.0)),
            center: None,
            radius: 0.0,
            points: Vec::new(),
            text: String::new(),
            font_size: 0.0,
            locked: false,
            end_cap: cap,
            filled: false,
        });
        let set =
            generate(&board, &FabExtras::default(), &FabOptions::all("fab")).expect("generates");
        let gerber = super::file(&set, "fab-copper-l1-top.gbr").expect("the top copper");
        gerber.matches("G36*").count()
    };
    assert_eq!(regions(EndCap::Square), regions(EndCap::Round) + 1);
}

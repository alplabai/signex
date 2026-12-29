//! #4299: Board Print / PDF draws each pour kept the board-edge clearance
//! of its rule, the copper the fabrication files hold; with no gap the PDF
//! is the one it was.

use signex_drc::{DrcRules, Limit, NetScope, UserRule};
use signex_types::violation::Severity;

use super::*;
use crate::board_report::tests::fixture;

/// The fixture board (50 x 30 mm) with a VCC pour drawn past its outline.
fn poured() -> PcbBoard {
    let mut board = fixture();
    let pour = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(4299),
        "net": 1,
        "layer": "TopCopper",
        "fill_type": "pour",
        "clearance": 0.2,
        "outline": [
            { "x": -1.0, "y": -1.0 }, { "x": 51.0, "y": -1.0 },
            { "x": 51.0, "y": 31.0 }, { "x": -1.0, "y": 31.0 },
        ],
    }))
    .expect("a pour");
    board.zones.push(pour);
    board
}

/// The gaps of a board-wide `on edge require clearance >= 1mm`.
fn edge_gaps(board: &PcbBoard) -> EdgeGaps {
    let rule = UserRule {
        name: "edge".into(),
        severity: Severity::Error,
        message: None,
        nets: NetScope::Board,
        layers: None,
        pair: None,
        limits: vec![Limit::MinEdgeClearance(1_000_000)],
    };
    DrcRules::new(200_000)
        .with_user_rules(board, &[], vec![rule])
        .pour_edge_gaps(board)
}

fn top() -> BoardPrintOptions {
    BoardPrintOptions {
        sets: vec![BoardLayerSet::Top],
        pages: BoardPrintPages::PerSet,
        ..BoardPrintOptions::default()
    }
}

fn pdf(board: &PcbBoard, gaps: &EdgeGaps) -> Vec<u8> {
    let text = BoardPrintText::default();
    (board_pdf_marked(board, &top(), &text, &HashSet::new(), gaps))
        .expect("pdf")
        .bytes
}

/// The first point of each ring of the pours' fills `gaps` keep, as a top
/// page of `board` writes it (`x y m`).
fn ring_starts(board: &PcbBoard, gaps: &EdgeGaps) -> Vec<String> {
    let print = top();
    let page = print.page_size.dimensions_mm(print.orientation);
    let frame = PageFrame::new(board, &print, page, false);
    let fills = pcb_geom::zone_fills_for_output_keeping_edges(board, gaps);
    let mut fonts = crate::pdf::embed::FontUsage::new();
    let mut surface = PdfSurface::new(&mut fonts);
    let black = (0.0, 0.0, 0.0);
    draw::draw_zones(
        &mut surface,
        board,
        &fills,
        &frame,
        BoardLayerSet::Top,
        black,
    );
    let ops = String::from_utf8(surface.finish()).expect("ops");
    (ops.lines())
        .filter(|line| line.ends_with(" m"))
        .map(str::to_string)
        .collect()
}

#[test]
fn a_printed_pour_keeps_the_edge_rules_gap() {
    let board = poured();
    let gaps = edge_gaps(&board);
    assert!(!gaps.is_empty());
    let kept = ring_starts(&board, &gaps);
    assert_ne!(kept, ring_starts(&board, &EdgeGaps::none()));
    let printed = String::from_utf8_lossy(&pdf(&board, &gaps)).into_owned();
    for start in &kept {
        assert!(printed.contains(start.as_str()), "{start} is not printed");
    }
    assert_ne!(pdf(&board, &gaps), pdf(&board, &EdgeGaps::none()));
}

#[test]
fn a_print_with_no_gap_is_the_print_it_was() {
    let board = poured();
    let print = board_pdf(&board, &top(), &BoardPrintText::default()).expect("pdf");
    assert_eq!(pdf(&board, &EdgeGaps::none()), print.bytes);
}

//! #3376: Board Print and the assembly drawings mark the footprints the
//! printed variant leaves out as the board view does: faint under a cross on
//! a layer page of their side, crossed out on their side's drawing.

use std::collections::HashSet;

use signex_types::pcb_layer::BoardSide;
use uuid::Uuid;

use super::*;
use crate::assembly::not_fitted::{CROSS_MARGIN_MM, cross_strokes};
use crate::assembly::{AssemblyInk, AssemblyMark};
use crate::board_report::tests::fixture;

/// The uuid of the fixture's footprint `reference`.
fn uuid_of(board: &PcbBoard, reference: &str) -> Uuid {
    board
        .footprints
        .iter()
        .find(|fp| fp.reference == reference)
        .map(|fp| fp.uuid)
        .expect("the footprint")
}

/// The stroke operator of the not-fitted ink, as the page writes it.
fn cross_ink() -> String {
    let (r, g, b) = AssemblyInk::NotFitted.rgb(false);
    format!("{r} {g} {b} RG")
}

/// The operators a page of `sets` draws with `not_fitted` marked.
fn page_ops(
    board: &PcbBoard,
    sets: &[BoardLayerSet],
    not_fitted: &HashSet<Uuid>,
    monochrome: bool,
) -> String {
    let print = BoardPrintOptions {
        sets: sets.to_vec(),
        monochrome,
        title_block: false,
        ..BoardPrintOptions::default()
    };
    let page = print.page_size.dimensions_mm(print.orientation);
    let frame = PageFrame::new(board, &print, page, false);
    let fills = pcb_geom::zone_fills(board);
    let mut fonts = crate::pdf::embed::FontUsage::new();
    let mut surface = PdfSurface::new(&mut fonts);
    let marked = draw::Marked { sets, not_fitted };
    draw::page_marked(&mut surface, board, &fills, &print, &frame, &marked);
    String::from_utf8(surface.finish()).expect("ops")
}

/// The not-fitted strokes of a drawing.
fn not_fitted_strokes(marks: &[AssemblyMark]) -> usize {
    marks
        .iter()
        .filter(|mark| {
            matches!(
                mark,
                AssemblyMark::Stroke {
                    ink: AssemblyInk::NotFitted,
                    ..
                }
            )
        })
        .count()
}

#[test]
fn the_cross_runs_corner_to_corner_over_the_pads_widened_by_the_margin() {
    let board = fixture();
    let r1 = board
        .footprints
        .iter()
        .find(|fp| fp.reference == "R1")
        .expect("R1");
    let pads: Vec<_> = r1
        .pads
        .iter()
        .filter_map(|pad| pcb_geom::pad_shape(r1, pad).ok())
        .flat_map(|shape| shape.ring(8))
        .map(|p| p.to_mm())
        .collect();
    let min_x = pads.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let max_y = pads.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
    let [first, second] = cross_strokes(r1).expect("R1 has pads");
    assert!((first[0].x - (min_x - CROSS_MARGIN_MM)).abs() < 1e-6);
    assert!((first[1].y - (max_y + CROSS_MARGIN_MM)).abs() < 1e-6);
    assert_eq!(second[0].x, first[0].x, "the other diagonal");
    assert_eq!(second[0].y, first[1].y);
}

#[test]
fn a_footprint_without_pads_has_no_cross() {
    let board = fixture();
    let standoff = board
        .footprints
        .iter()
        .find(|fp| fp.reference == "MH1")
        .expect("MH1");
    assert!(cross_strokes(standoff).is_none());
}

#[test]
fn an_assembly_drawing_crosses_out_a_not_fitted_part_on_its_side_only() {
    let board = fixture();
    let r1 = HashSet::from([uuid_of(&board, "R1")]);
    let top = crate::assembly::assembly_drawing_marked(&board, BoardSide::Top, &r1);
    assert_eq!(not_fitted_strokes(&top.marks), 2, "one cross over R1");
    let bottom = crate::assembly::assembly_drawing_marked(&board, BoardSide::Bottom, &r1);
    assert_eq!(not_fitted_strokes(&bottom.marks), 0, "R1 is a top part");
    let unmarked = crate::assembly::assembly_drawing(&board, BoardSide::Top);
    assert_eq!(not_fitted_strokes(&unmarked.marks), 0);
    assert_eq!(
        top.marks.len(),
        unmarked.marks.len() + 2,
        "nothing else changes"
    );
    assert!(
        matches!(
            top.marks.last(),
            Some(AssemblyMark::Stroke {
                ink: AssemblyInk::Outline,
                ..
            })
        ),
        "the outline stays on top"
    );
}

#[test]
fn a_layer_page_draws_the_cross_and_the_pads_faint() {
    let board = fixture();
    let r1 = HashSet::from([uuid_of(&board, "R1")]);
    let plain = page_ops(&board, &[BoardLayerSet::Top], &HashSet::new(), false);
    let marked = page_ops(&board, &[BoardLayerSet::Top], &r1, false);
    assert!(!plain.contains(&cross_ink()), "{plain}");
    assert!(marked.contains(&cross_ink()), "{marked}");
    // The Top Side ink, moved toward the paper.
    let [fr, fg, fb] = signex_types::schematic::greyed_ink([0.78, 0.12, 0.12], [1.0, 1.0, 1.0]);
    let faint = format!("{fr} {fg} {fb} rg");
    assert!(marked.contains(&faint), "R1's pads faint: {marked}");
    assert!(!plain.contains(&faint), "{plain}");
}

#[test]
fn a_page_of_the_other_side_draws_no_cross() {
    let board = fixture();
    let r1 = HashSet::from([uuid_of(&board, "R1")]);
    let bottom = page_ops(&board, &[BoardLayerSet::Bottom], &r1, false);
    assert!(!bottom.contains(&cross_ink()), "{bottom}");
    let c1 = HashSet::from([uuid_of(&board, "C1")]);
    let bottom = page_ops(&board, &[BoardLayerSet::Bottom], &c1, false);
    assert!(
        bottom.contains(&cross_ink()),
        "C1 is a bottom part: {bottom}"
    );
}

#[test]
fn monochrome_marks_in_black_with_no_faint_ink() {
    let board = fixture();
    let r1 = HashSet::from([uuid_of(&board, "R1")]);
    let ops = page_ops(&board, &[BoardLayerSet::Top], &r1, true);
    for line in ops.lines() {
        if line.ends_with(" rg") || line.ends_with(" RG") {
            let colour: Vec<&str> = line.split(' ').take(3).collect();
            assert!(
                colour == ["0", "0", "0"] || colour == ["1", "1", "1"],
                "only black ink and paper holes: {line}"
            );
        }
    }
}

#[test]
fn the_whole_pdf_marks_its_pages_and_the_unmarked_one_does_not() {
    let board = fixture();
    let r1 = HashSet::from([uuid_of(&board, "R1")]);
    let print = BoardPrintOptions {
        sets: vec![BoardLayerSet::Top, BoardLayerSet::AssemblyTop],
        ..BoardPrintOptions::default()
    };
    let text = BoardPrintText::default();
    let marked = board_pdf_marked(&board, &print, &text, &r1, &EdgeGaps::none()).expect("pdf");
    let plain = board_pdf(&board, &print, &text).expect("pdf");
    let has_cross = |bytes: &[u8]| String::from_utf8_lossy(bytes).matches(&cross_ink()).count();
    assert_eq!(has_cross(&plain.bytes), 0);
    assert_eq!(has_cross(&marked.bytes), 2, "the Top page and the drawing");
}

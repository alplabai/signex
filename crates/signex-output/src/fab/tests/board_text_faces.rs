//! #4383: a board string in a TrueType face, or inverted, is written as
//! regions, the same areas the check and the canvas read; one whose face
//! was not found is written in the stroke font and named in a note.

use std::sync::Arc;

use signex_types::pcb::{BoardText, PcbBoard};
use signex_types::pcb_text_face::{BoardTextFace, DrawnGlyphs, GlyphMiss, GlyphSource};
use uuid::Uuid;

use super::fixture::{fixture_board, p};
use crate::fab::collect;
use crate::fab::layers::{CopperStack, FabLayer};
use crate::fab::marks::Mark;
use crate::fab::notes::Tally;
use crate::fab::{FabExtras, FabNote, stroke_font_text_notes};

pub(super) const ROBOTO: &[u8] =
    include_bytes!("../../../../signex-app/assets/fonts/Roboto-Regular.ttf");

fn string(id: u128, layer: &str, face: BoardTextFace) -> BoardText {
    BoardText {
        uuid: Uuid::from_u128(id),
        text: "OB".into(),
        position: p(3.0, 3.0),
        layer: layer.into(),
        font_size: 1.5,
        rotation: 0.0,
        locked: false,
        face,
        mirrored: None,
        drawn_glyphs: None,
    }
}

fn roboto() -> BoardTextFace {
    BoardTextFace {
        font: Some("Roboto".into()),
        ..Default::default()
    }
}

fn drawn(mut text: BoardText) -> BoardText {
    let source = GlyphSource::of(&text).expect("a family");
    let glyphs = pcb_geom::draw_glyphs(ROBOTO, 0, source).expect("the face draws");
    text.drawn_glyphs = Some(Arc::new(glyphs));
    text
}

/// The (regions, strokes) on `layer`'s image of `board`.
pub(super) fn marks_on(board: &PcbBoard, layer: FabLayer) -> (usize, usize) {
    let extras = FabExtras::default();
    let stack = CopperStack::of(board, collect::used_copper(board, &extras).into_iter());
    let mut tally = Tally::default();
    let images = collect::collect(board, &extras, &stack, &mut tally);
    assert_eq!(tally.skipped, 0);
    let marks: Vec<&Mark> = images.get(&layer).into_iter().flatten().collect();
    let regions = marks
        .iter()
        .filter(|m| matches!(m, Mark::Region { .. }))
        .count();
    let strokes = marks
        .iter()
        .filter(|m| matches!(m, Mark::Stroke { .. }))
        .count();
    (regions, strokes)
}

pub(super) fn legend() -> FabLayer {
    FabLayer::of_token("TopSilkscreen").expect("a fab layer")
}

/// The (regions, strokes) `text` adds to the fixture board's legend, with
/// the board it was added to.
fn added_on_legend(text: BoardText) -> ((usize, usize), PcbBoard) {
    let mut board = fixture_board();
    let (regions, strokes) = marks_on(&board, legend());
    board.texts.push(text);
    let (with_regions, with_strokes) = marks_on(&board, legend());
    ((with_regions - regions, with_strokes - strokes), board)
}

#[test]
fn drawn_glyphs_are_dark_regions_cut_around_their_counters() {
    let text = drawn(string(91, "TopSilkscreen", roboto()));
    let ((regions, strokes), board) = added_on_legend(text);
    assert_eq!(strokes, 0, "no stroke font");
    // "O" and "B": their counters open the glyphs into pieces, no holes.
    assert!(regions > 2);
    assert!(stroke_font_text_notes(&board).is_empty());
}

/// Review #4383 item 1: a hole is clear polarity, and texts are written
/// last, so a hole would erase ink drawn under it. No text region has one.
#[test]
fn text_regions_carry_no_holes_so_ink_under_them_stays() {
    let inverted = BoardTextFace {
        inverted: true,
        ..Default::default()
    };
    for text in [
        drawn(string(95, "TopSilkscreen", roboto())),
        string(96, "TopSilkscreen", inverted),
    ] {
        let mut board = fixture_board();
        board.texts.push(text);
        let extras = FabExtras::default();
        let stack = CopperStack::of(&board, collect::used_copper(&board, &extras).into_iter());
        let images = collect::collect(&board, &extras, &stack, &mut Tally::default());
        let holed = (images.get(&legend()).into_iter().flatten())
            .filter(|m| matches!(m, Mark::Region { holes, .. } if !holes.is_empty()))
            .count();
        assert_eq!(holed, 0);
    }
}

/// Twice the area of the regions on `board`'s legend, exact.
fn legend_region_area(board: &PcbBoard) -> i128 {
    let extras = FabExtras::default();
    let stack = CopperStack::of(board, collect::used_copper(board, &extras).into_iter());
    let images = collect::collect(board, &extras, &stack, &mut Tally::default());
    (images.get(&legend()).into_iter().flatten())
        .filter_map(|m| match m {
            Mark::Region { outline, .. } => Some(pcb_geom::twice_signed_area(outline).abs()),
            _ => None,
        })
        .sum()
}

/// Review #4383 round 2, R3: the hole-free pieces cover the ink and no
/// more, so a counter split short of its budget (its outer ring kept,
/// the counter filled) fails here.
#[test]
fn text_region_pieces_cover_the_inks_net_area() {
    let inverted = BoardTextFace {
        inverted: true,
        ..Default::default()
    };
    for text in [
        drawn(string(97, "TopSilkscreen", roboto())),
        string(98, "TopSilkscreen", inverted),
    ] {
        let Ok(pcb_geom::BoardTextInk::Filled(ink)) = pcb_geom::board_text_ink(&text) else {
            panic!("filled ink");
        };
        let net: i128 = ink.iter().map(|area| area.twice_area()).sum();
        let mut board = fixture_board();
        let before = legend_region_area(&board);
        board.texts.push(text);
        let added = legend_region_area(&board) - before;
        // The pieces are cut on the nm grid: a few nm2 per cut at most.
        let slack = net / 1000;
        assert!((added - net).abs() <= slack, "pieces {added}, ink {net}");
    }
}

#[test]
fn a_face_not_found_is_written_in_strokes_and_noted() {
    let mut text = string(92, "TopSilkscreen", roboto());
    let source = GlyphSource::of(&text).expect("a family");
    text.drawn_glyphs = Some(Arc::new(DrawnGlyphs::missed(
        source,
        GlyphMiss::NotInProject,
    )));
    let ((regions, strokes), board) = added_on_legend(text);
    assert_eq!(regions, 0);
    assert!(strokes > 0);
    assert_eq!(
        stroke_font_text_notes(&board),
        vec![FabNote::TextInStrokeFont {
            id: Uuid::from_u128(92),
            family: "Roboto".into(),
            miss: GlyphMiss::NotInProject,
        }]
    );
}

#[test]
fn inverted_stroke_text_is_a_region() {
    let face = BoardTextFace {
        inverted: true,
        ..Default::default()
    };
    let ((regions, strokes), board) = added_on_legend(string(93, "TopSilkscreen", face));
    assert_eq!(strokes, 0);
    assert!(regions >= 1);
    assert!(stroke_font_text_notes(&board).is_empty(), "no family named");
}

/// On copper the regions are what the check reads: the shared conversion
/// takes the same areas, so nothing is skipped.
#[test]
fn drawn_glyphs_on_copper_are_regions_too() {
    let mut board = fixture_board();
    let copper = FabLayer::of_token("TopCopper").expect("a fab layer");
    let (before, _) = marks_on(&board, copper);
    board.texts.push(drawn(string(94, "TopCopper", roboto())));
    let (regions, _) = marks_on(&board, copper);
    assert!(regions > before + 2, "the glyphs in hole-free pieces");
    assert!(
        !pcb_geom::board_text_copper(&board.texts[0])
            .unwrap()
            .is_empty()
    );
}

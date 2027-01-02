//! #4383: a footprint's designator in a TrueType face, or inverted, is
//! written as regions, as a board string is; one whose face was not found
//! is written in the stroke font and named in a note.

use std::sync::Arc;

use signex_types::pcb::PcbBoard;
use signex_types::pcb_text_face::{BoardTextFace, DrawnGlyphs, GlyphMiss, GlyphSource};
use signex_types::property::PcbProperty;

use super::board_text_faces::{ROBOTO, legend, marks_on};
use super::fixture::{fixture_board, p};
use crate::fab::{FabNote, stroke_font_text_notes};

fn designator(face: BoardTextFace) -> PcbProperty {
    PcbProperty {
        key: "Reference".into(),
        value: "OB".into(),
        position: Some(p(0.0, 2.0)),
        layer: Some("TopSilkscreen".into()),
        font_size: Some(1.5),
        face,
        ..Default::default()
    }
}

fn roboto() -> BoardTextFace {
    BoardTextFace {
        font: Some("Roboto".into()),
        ..Default::default()
    }
}

fn drawn(mut property: PcbProperty) -> PcbProperty {
    let source = GlyphSource::of_property(&property).expect("a family");
    let glyphs = pcb_geom::draw_glyphs(ROBOTO, 0, source).expect("the face draws");
    property.drawn_glyphs = Some(Arc::new(glyphs));
    property
}

/// The (regions, strokes) the first fixture footprint's designator adds to
/// the legend, with the board it was put on.
fn added_on_legend(property: PcbProperty) -> ((usize, usize), PcbBoard) {
    let mut board = fixture_board();
    board.footprints[0].layer = "TopCopper".into();
    let (regions, strokes) = marks_on(&board, legend());
    board.footprints[0].properties.push(property);
    let (with_regions, with_strokes) = marks_on(&board, legend());
    ((with_regions - regions, with_strokes - strokes), board)
}

#[test]
fn a_designators_glyphs_are_regions_with_their_counters() {
    let ((regions, strokes), board) = added_on_legend(drawn(designator(roboto())));
    assert_eq!(strokes, 0, "no stroke font");
    // "O" and "B" with their counters, cut into hole-free dark pieces as a
    // board string's are: more pieces than letters.
    assert!(regions > 2, "{regions}");
    assert!(stroke_font_text_notes(&board).is_empty());
}

#[test]
fn a_designators_face_not_found_is_written_in_strokes_and_noted() {
    let mut property = designator(roboto());
    let source = GlyphSource::of_property(&property).expect("a family");
    property.drawn_glyphs = Some(Arc::new(DrawnGlyphs::missed(
        source,
        GlyphMiss::NotInProject,
    )));
    let ((regions, strokes), board) = added_on_legend(property);
    assert_eq!(regions, 0);
    assert!(strokes > 0);
    assert_eq!(
        stroke_font_text_notes(&board),
        vec![FabNote::FootprintTextInStrokeFont {
            designator: board.footprints[0].reference.clone(),
            field: "designator",
            family: "Roboto".into(),
            miss: GlyphMiss::NotInProject,
        }]
    );
}

/// A designator the glyph pass has not reached yet is written in strokes
/// with no note, as a board string is.
#[test]
fn a_designator_not_yet_drawn_is_not_noted() {
    let ((regions, strokes), board) = added_on_legend(designator(roboto()));
    assert_eq!(regions, 0);
    assert!(strokes > 0);
    assert!(stroke_font_text_notes(&board).is_empty());
}

#[test]
fn an_inverted_stroke_designator_is_a_region() {
    let face = BoardTextFace {
        inverted: true,
        ..Default::default()
    };
    let ((regions, strokes), board) = added_on_legend(designator(face));
    assert_eq!(strokes, 0);
    assert!(regions >= 1);
    assert!(stroke_font_text_notes(&board).is_empty(), "no family named");
}

/// A hidden designator writes nothing and is not noted.
#[test]
fn a_hidden_designator_in_a_missing_face_is_not_noted() {
    let hidden = PcbProperty {
        hidden: true,
        ..designator(roboto())
    };
    let ((regions, strokes), board) = added_on_legend(hidden);
    assert_eq!((regions, strokes), (0, 0));
    assert!(stroke_font_text_notes(&board).is_empty());
}

/// A designator on copper that gives no copper (an inverted margin out of
/// bounds) is left out of the Gerber and named in a note, as a board string
/// on copper is (#4383).
#[test]
fn a_refused_copper_designator_is_named_in_a_note() {
    use crate::fab::{DrawnCopperItem, FabExtras, FabOptions, generate};
    use signex_types::pcb_layer::CopperLayer;
    let mut board = fixture_board();
    board.footprints[0].layer = "TopCopper".into();
    let face = BoardTextFace {
        inverted: true,
        inverted_margin: Some(-1.0),
        ..Default::default()
    };
    board.footprints[0].properties.push(PcbProperty {
        layer: Some("TopCopper".into()),
        ..designator(face)
    });
    let gerber_only = FabOptions {
        drill: false,
        centroid: false,
        test_netlist: false,
        ipc2581: false,
        odb: None,
        ..FabOptions::all("fab")
    };
    let set = generate(&board, &FabExtras::default(), &gerber_only).expect("generates");
    let want = DrawnCopperItem::FootprintText {
        footprint: board.footprints[0].uuid,
        field: pcb_geom::BoardTextField::Designator,
    };
    let named = set.notes.iter().filter(|note| {
        matches!(note, FabNote::DrawnCopperSkipped { item, layer: CopperLayer::Top, .. }
            if *item == want)
    });
    assert_eq!(named.count(), 1, "{:?}", set.notes);
}

/// #4582: a footprint's free text whose face was not found is written in
/// strokes and named in a note by its footprint and its place.
#[test]
fn a_free_texts_face_not_found_is_written_in_strokes_and_noted() {
    let mut board = fixture_board();
    board.footprints[0].layer = "TopCopper".into();
    let (regions, strokes) = marks_on(&board, legend());
    let mut text = signex_types::pcb::FpGraphic {
        graphic_type: "text".into(),
        layer: "TopSilkscreen".into(),
        width: 0.0,
        start: None,
        end: None,
        center: None,
        mid: None,
        radius: 0.0,
        points: Vec::new(),
        text: "OB".into(),
        font_size: 1.5,
        position: Some(p(0.0, 2.0)),
        rotation: 0.0,
        fill: String::new(),
        text_style: Default::default(),
    };
    text.text_style.face = roboto();
    let source = GlyphSource::of_free_text(&text).expect("a family");
    text.text_style.drawn_glyphs = Some(Arc::new(DrawnGlyphs::missed(
        source,
        GlyphMiss::NotInProject,
    )));
    board.footprints[0].graphics.push(text);
    let (with_regions, with_strokes) = marks_on(&board, legend());
    assert_eq!(with_regions, regions);
    assert!(with_strokes > strokes);
    assert_eq!(
        stroke_font_text_notes(&board),
        vec![FabNote::FreeTextInStrokeFont {
            designator: board.footprints[0].reference.clone(),
            number: board.footprints[0].graphics.len(),
            family: "Roboto".into(),
            miss: GlyphMiss::NotInProject,
        }]
    );
}

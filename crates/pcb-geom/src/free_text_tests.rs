//! #4582: a footprint's free text draws as the board string it is: placed
//! by its footprint, mirrored by its own mirror or else by its footprint's
//! side (the one board string rule), and inked, as copper too, as a board
//! string of the same text, face and place. The face is one the app already
//! ships; no font is added for the tests.

use std::sync::Arc;

use signex_types::pcb::PcbBoard;
use signex_types::pcb_text_face::{BoardTextFace, FreeTextStyle};
use signex_types::schematic::HAlign;
use uuid::Uuid;

use super::*;
use crate::board_text_glyphs::{FaceBytes, FaceLookup, GlyphTarget, glyph_work, put_glyphs};
use crate::board_text_shape::{BoardTextInk, board_text_ink};
use crate::drawn_copper::{board_text_copper, pen_strokes};
use crate::footprint_copper::footprint_graphic_copper;
use crate::stroke_font::text_strokes;

const ROBOTO: &[u8] = include_bytes!("../../signex-app/assets/fonts/Roboto-Regular.ttf");
const FP: u128 = 0x4582;

fn face() -> FaceBytes {
    FaceBytes::checked("assets/fonts/a.ttf", Arc::new(ROBOTO.to_vec()), 0).expect("a font")
}

fn roboto() -> BoardTextFace {
    BoardTextFace {
        font: Some("Roboto".into()),
        ..Default::default()
    }
}

fn footprint(rotation: f64, layer: &str, text: FpGraphic) -> Footprint {
    Footprint {
        uuid: Uuid::from_u128(FP),
        reference: "J5".into(),
        value: String::new(),
        footprint_id: String::new(),
        position: Point::new(10.0, 20.0),
        rotation,
        layer: layer.into(),
        locked: false,
        pads: Vec::new(),
        graphics: vec![text],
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

/// A free text "J5" at (1, 0.5) in its footprint, turned 10 degrees.
fn free_text(layer: &str, text_style: FreeTextStyle) -> FpGraphic {
    FpGraphic {
        graphic_type: "text".into(),
        layer: layer.into(),
        width: 0.0,
        start: None,
        end: None,
        center: None,
        mid: None,
        radius: 0.0,
        points: Vec::new(),
        text: "J5".into(),
        font_size: 1.0,
        position: Some(Point::new(1.0, 0.5)),
        rotation: 10.0,
        fill: String::new(),
        text_style,
    }
}

fn board(footprints: Vec<Footprint>, texts: Vec<BoardText>) -> PcbBoard {
    PcbBoard {
        stackup: None,
        rooms: Vec::new(),
        free: Default::default(),
        sketch: None,
        options: Default::default(),
        uuid: Uuid::from_u128(1),
        version: 1,
        generator: String::new(),
        thickness: 1.6,
        outline: Vec::new(),
        layers: Vec::new(),
        setup: None,
        nets: Vec::new(),
        footprints,
        segments: Vec::new(),
        vias: Vec::new(),
        zones: Vec::new(),
        graphics: Vec::new(),
        texts,
        unknown: Default::default(),
    }
}

fn text_placement(fp: &Footprint) -> TextPlacement {
    match footprint_graphic_placement(fp, &fp.graphics[0]) {
        Ok(Some(PlacedGraphic {
            shape: GraphicShape::Text(at),
            ..
        })) => at,
        other => panic!("a placed text: {other:?}"),
    }
}

fn own_mirror(mirrored: bool) -> FreeTextStyle {
    FreeTextStyle {
        mirrored: Some(mirrored),
        ..FreeTextStyle::default()
    }
}

/// A free text that sets nothing is placed, and inked as copper, as it was
/// before it took the board string's rule: by its footprint, mirrored on
/// the bottom side, in the stroke font at its size.
#[test]
fn a_stroke_free_text_is_placed_and_inked_as_before() {
    let fp = footprint(
        30.0,
        "BottomCopper",
        free_text("BottomCopper", FreeTextStyle::default()),
    );
    let placement = Placement::of_footprint(&fp).expect("placed");
    let local = PointNm::from_mm(Point::new(1.0, 0.5), "local").expect("local");
    let before = place_text(&placement, local, 10.0);
    assert!(before.mirrored);
    assert_eq!(text_placement(&fp), before);

    let strokes = text_strokes("J5", &before, 1.0, HAlign::Center).expect("strokes");
    let copper = pen_strokes(strokes, 1.0).expect("pen");
    assert_eq!(
        footprint_graphic_copper(&fp, &fp.graphics[0]).expect("copper"),
        copper
    );
}

/// A free text's own mirror wins over its footprint's side, either way: on
/// a bottom-side part it can read unmirrored, on a top-side part mirrored.
/// Only the mirror changes; the place and turn stay the side's.
#[test]
fn a_free_text_mirrored_against_its_side_is_drawn_as_set() {
    for (layer, own) in [("BottomCopper", false), ("TopCopper", true)] {
        let by_side = footprint(30.0, layer, free_text(layer, FreeTextStyle::default()));
        let own_set = footprint(30.0, layer, free_text(layer, own_mirror(own)));
        let side = text_placement(&by_side);
        let set = text_placement(&own_set);
        assert_eq!(side.mirrored, !own, "{layer}");
        assert_eq!(set.mirrored, own, "{layer}");
        assert_eq!(
            (set.anchor, set.rotation_deg),
            (side.anchor, side.rotation_deg)
        );

        let text = footprint_free_text(&own_set, &own_set.graphics[0])
            .expect("placed")
            .expect("a text");
        assert_eq!(board_text_placement(&text).expect("placed"), set);
        let Ok(BoardTextInk::Strokes { strokes, .. }) = board_text_ink(&text) else {
            panic!("strokes");
        };
        let expected = text_strokes("J5", &set, 1.0, HAlign::Center).expect("strokes");
        assert_eq!(strokes, expected, "{layer}");
    }
}

/// A free text in a family owes its glyphs as a board string does, and
/// then leaves the marks, on the canvas and as copper, of a board string
/// of the same text, face and place; a second pass owes nothing.
#[test]
fn a_truetype_free_text_leaves_the_marks_of_the_same_board_string() {
    let style = FreeTextStyle {
        face: roboto(),
        ..FreeTextStyle::default()
    };
    let mut fp = footprint(0.0, "TopCopper", free_text("TopSilkscreen", style));
    fp.graphics[0].rotation = 0.0;
    let string = BoardText {
        uuid: Uuid::from_u128(2),
        text: "J5".into(),
        position: Point::new(11.0, 20.5),
        layer: "TopSilkscreen".into(),
        font_size: 1.0,
        rotation: 0.0,
        locked: false,
        face: roboto(),
        mirrored: None,
        drawn_glyphs: None,
    };
    let mut board = board(vec![fp], vec![string]);
    let face = face();

    let work = glyph_work(&board, |_| FaceLookup::Ready(&face));
    let target = GlyphTarget::FreeText {
        footprint: Uuid::from_u128(FP),
        graphic: 0,
    };
    assert!(
        work.updates
            .iter()
            .any(|(t, g)| *t == target && g.is_some())
    );
    put_glyphs(&mut board, work.updates);
    let again = glyph_work(&board, |_| FaceLookup::Ready(&face));
    assert!(again.updates.is_empty(), "{:?}", again.updates);
    // The free text's glyphs alone tell the boards apart for a cache.
    let mut without = board.clone();
    without.footprints[0].graphics[0].text_style.drawn_glyphs = None;
    assert!(without == board && !without.has_same_drawn_glyphs(&board));

    let fp = &board.footprints[0];
    let free = footprint_free_text(fp, &fp.graphics[0])
        .expect("placed")
        .expect("a text");
    let string = &board.texts[0];
    let ink = board_text_ink(&free).expect("inked");
    assert!(matches!(&ink, BoardTextInk::Filled(areas) if !areas.is_empty()));
    assert_eq!(ink, board_text_ink(string).expect("inked"));
    assert_eq!(
        footprint_graphic_copper(fp, &fp.graphics[0]).expect("copper"),
        board_text_copper(string).expect("copper")
    );
}

/// A note names a free text by its footprint's designator and its place
/// among the footprint's drawings, and its family is the text's own.
#[test]
fn a_free_text_is_named_by_its_designator_and_place() {
    let style = FreeTextStyle {
        face: roboto(),
        ..FreeTextStyle::default()
    };
    let board = board(
        vec![footprint(
            0.0,
            "TopCopper",
            free_text("TopSilkscreen", style),
        )],
        Vec::new(),
    );
    let target = GlyphTarget::FreeText {
        footprint: Uuid::from_u128(FP),
        graphic: 0,
    };
    assert_eq!(target.label(&board), "J5 text 1");
    assert_eq!(target.family(&board), Some("Roboto"));
}

/// The free text of `fp` and a board string at the place, turn and mirror
/// `mirrored` it is expected to draw at, with the same face, after one glyph
/// pass: they leave the same ink and the same copper.
fn assert_same_marks_as_string(fp: Footprint, mirrored: bool) {
    let graphic = &fp.graphics[0];
    let placement = Placement::of_footprint(&fp).expect("placed");
    let local = PointNm::from_mm(Point::new(1.0, 0.5), "local").expect("local");
    let at = place_text(&placement, local, graphic.rotation);
    let string = BoardText {
        uuid: Uuid::from_u128(2),
        text: graphic.text.clone(),
        position: at.anchor.to_mm(),
        layer: graphic.layer.clone(),
        font_size: graphic.font_size,
        rotation: at.rotation_deg,
        locked: false,
        face: graphic.text_style.face.clone(),
        mirrored: Some(mirrored),
        drawn_glyphs: None,
    };
    let mut board = board(vec![fp], vec![string]);
    let face = face();
    let work = glyph_work(&board, |_| FaceLookup::Ready(&face));
    put_glyphs(&mut board, work.updates);

    let fp = &board.footprints[0];
    let free = footprint_free_text(fp, &fp.graphics[0])
        .expect("placed")
        .expect("a text");
    let placed = board_text_placement(&free).expect("placed");
    assert_eq!(placed.mirrored, mirrored);
    assert_eq!(
        (placed.anchor, placed.rotation_deg),
        (at.anchor, at.rotation_deg)
    );
    let string = &board.texts[0];
    let ink = board_text_ink(&free).expect("inked");
    assert!(matches!(&ink, BoardTextInk::Filled(areas) if !areas.is_empty()));
    assert_eq!(ink, board_text_ink(string).expect("inked"));
    assert_eq!(
        footprint_graphic_copper(fp, &fp.graphics[0]).expect("copper"),
        board_text_copper(string).expect("copper")
    );
}

/// On a bottom-side part turned 30 degrees, a free text turned 10 in a
/// family draws as the board string at its place: mirrored by the side,
/// or unmirrored by its own mirror.
#[test]
fn a_bottom_truetype_free_text_leaves_the_marks_of_the_same_board_string() {
    for (own, mirrored) in [(None, true), (Some(false), false)] {
        let style = FreeTextStyle {
            face: roboto(),
            mirrored: own,
            ..FreeTextStyle::default()
        };
        let fp = footprint(30.0, "BottomCopper", free_text("BottomSilkscreen", style));
        assert_same_marks_as_string(fp, mirrored);
    }
}

/// An inverted free text in the stroke font on a bottom-side part draws
/// the box of the board string at its place.
#[test]
fn an_inverted_free_text_leaves_the_marks_of_the_same_board_string() {
    let mut style = FreeTextStyle::default();
    style.face.inverted = true;
    let fp = footprint(30.0, "BottomCopper", free_text("BottomSilkscreen", style));
    assert_same_marks_as_string(fp, true);
}

/// A drawing that is not a text is no free text.
#[test]
fn a_line_is_no_free_text() {
    let mut fp = footprint(
        0.0,
        "TopCopper",
        free_text("TopSilkscreen", FreeTextStyle::default()),
    );
    fp.graphics[0].graphic_type = "line".into();
    assert_eq!(footprint_free_text(&fp, &fp.graphics[0]), Ok(None));
}

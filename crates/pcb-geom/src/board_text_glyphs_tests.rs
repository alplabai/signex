//! #4383: the glyph work a board owes. The face is one the app already
//! ships; no font is added for the tests.

use std::sync::Arc;

use signex_types::pcb::{BoardText, PcbBoard, Point};
use signex_types::pcb_text_face::GlyphSource;
use uuid::Uuid;

use super::*;

const ROBOTO: &[u8] = include_bytes!("../../signex-app/assets/fonts/Roboto-Regular.ttf");

fn face() -> FaceBytes {
    FaceBytes::checked(Arc::from(ROBOTO), 0).expect("a font")
}

fn text(id: u128, family: Option<&str>) -> BoardText {
    let mut text = BoardText {
        uuid: Uuid::from_u128(id),
        text: "AB".into(),
        position: Point::new(0.0, 0.0),
        layer: "TopSilkscreen".into(),
        font_size: 1.0,
        rotation: 0.0,
        locked: false,
        face: Default::default(),
        drawn_glyphs: None,
    };
    text.face.font = family.map(str::to_string);
    text
}

fn board(texts: Vec<BoardText>) -> PcbBoard {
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
        footprints: Vec::new(),
        segments: Vec::new(),
        vias: Vec::new(),
        zones: Vec::new(),
        graphics: Vec::new(),
        texts,
        unknown: Default::default(),
    }
}

fn apply(board: &mut PcbBoard, work: &GlyphWork) {
    for (id, drawn) in &work.updates {
        let text = board.texts.iter_mut().find(|t| t.uuid == *id).unwrap();
        text.drawn_glyphs = drawn.clone();
    }
}

#[test]
fn a_face_not_looked_for_yet_is_wanted_once_and_nothing_is_drawn() {
    let board = board(vec![text(2, Some(" Roboto ")), text(3, Some("roboto"))]);

    let work = glyph_work(&board, |_| FaceLookup::Unknown);

    assert!(work.updates.is_empty());
    let wanted: Vec<_> = work.wanted.iter().map(|w| w.family.as_str()).collect();
    assert_eq!(wanted, ["roboto"], "one face for both spellings");
}

#[test]
fn a_face_at_hand_draws_the_strings_and_a_second_run_finds_nothing() {
    let face = face();
    let mut board = board(vec![text(2, Some("Roboto")), text(3, None)]);

    let work = glyph_work(&board, |_| FaceLookup::Ready(&face));
    assert_eq!(work.updates.len(), 1, "the stroke string owes nothing");
    assert!(work.updates[0].1.is_some());
    apply(&mut board, &work);
    assert!(board.texts[0].glyphs().is_some());

    let again = glyph_work(&board, |_| FaceLookup::Ready(&face));
    assert!(again.updates.is_empty() && again.wanted.is_empty());
}

#[test]
fn an_edited_string_is_drawn_again() {
    let face = face();
    let mut board = board(vec![text(2, Some("Roboto"))]);
    let first = glyph_work(&board, |_| FaceLookup::Ready(&face));
    apply(&mut board, &first);

    board.texts[0].text = "ABC".into();
    let work = glyph_work(&board, |_| FaceLookup::Ready(&face));

    assert_eq!(work.updates.len(), 1);
    let drawn = work.updates[0].1.as_deref().expect("drawn");
    assert_eq!(drawn.drawn_for, GlyphSource::of(&board.texts[0]).unwrap());
}

#[test]
fn a_missing_face_drops_old_glyphs_so_the_stroke_font_draws() {
    let face = face();
    let mut board = board(vec![text(2, Some("Roboto"))]);
    let first = glyph_work(&board, |_| FaceLookup::Ready(&face));
    apply(&mut board, &first);
    board.texts[0].face.font = Some("Other".into());

    let work = glyph_work(&board, |_| FaceLookup::Missing);

    assert_eq!(work.updates, vec![(Uuid::from_u128(2), None)]);
    assert!(work.wanted.is_empty());
    let missing: Vec<_> = work.missing.iter().map(|w| w.family.as_str()).collect();
    assert_eq!(missing, ["other"]);
}

#[test]
fn a_string_back_in_the_stroke_font_drops_its_glyphs() {
    let face = face();
    let mut board = board(vec![text(2, Some("Roboto"))]);
    let first = glyph_work(&board, |_| FaceLookup::Ready(&face));
    apply(&mut board, &first);
    board.texts[0].face.font = None;

    let work = glyph_work(&board, |_| FaceLookup::Unknown);

    assert_eq!(work.updates, vec![(Uuid::from_u128(2), None)]);
}

#[test]
fn bytes_that_are_no_font_are_refused_once() {
    let refused = FaceBytes::checked(Arc::from(&b"not a font"[..]), 0);
    assert!(matches!(refused, Err(GlyphFault::NotAFont)));
}

#[test]
fn a_regular_face_says_it_is_neither_bold_nor_italic() {
    let face = face();
    assert!(!face.is_bold());
    assert!(!face.is_italic());
}

//! #4383: a board string's ink is its strokes, as before, unless its
//! TrueType glyphs are drawn or it is inverted; then it is filled areas,
//! placed, turned and mirrored as stroke text is.

use std::sync::Arc;

use signex_types::pcb::{BoardText, Point};
use signex_types::pcb_text_face::{BoardTextFace, GlyphSource};
use signex_types::schematic::HAlign;

use super::*;
use crate::region::{hole_free_pieces, twice_signed_area};
use crate::shape::Shape;

const ROBOTO: &[u8] = include_bytes!("../../signex-app/assets/fonts/Roboto-Regular.ttf");

fn string(content: &str, layer: &str, face: BoardTextFace) -> BoardText {
    BoardText {
        uuid: uuid::Uuid::from_u128(0x4383),
        text: content.into(),
        position: Point::new(10.0, 20.0),
        layer: layer.into(),
        font_size: 2.0,
        rotation: 0.0,
        locked: false,
        face,
        drawn_glyphs: None,
    }
}

fn roboto() -> BoardTextFace {
    BoardTextFace {
        font: Some("Roboto".into()),
        ..Default::default()
    }
}

/// `text` with its glyphs drawn from the shipped Roboto face.
fn drawn(mut text: BoardText) -> BoardText {
    let source = GlyphSource::of(&text).expect("a family");
    let glyphs = crate::draw_glyphs(ROBOTO, 0, source).expect("the face draws");
    text.drawn_glyphs = Some(Arc::new(glyphs));
    text
}

fn areas(ink: BoardTextInk) -> Vec<Polygon> {
    match ink {
        BoardTextInk::Filled(areas) => areas,
        BoardTextInk::Strokes { .. } => panic!("strokes, not areas"),
    }
}

fn area_mm2(areas: &[Polygon]) -> f64 {
    let twice: i128 = areas.iter().map(Polygon::twice_area).sum();
    twice as f64 / 2.0 / 1e12
}

/// A string with no face key is its strokes, exactly as before #4383.
#[test]
fn a_plain_string_is_its_strokes() {
    let text = string("AB", "TopSilkscreen", BoardTextFace::default());
    let at = crate::graphic::board_text_placement(&text).unwrap();
    let ink = board_text_ink(&text).unwrap();
    assert_eq!(
        ink,
        BoardTextInk::Strokes {
            strokes: text_strokes("AB", &at, 2.0, HAlign::Center).unwrap(),
            pen_mm: text_stroke_width_mm(2.0),
        }
    );
}

/// A family whose glyphs are not drawn falls back to the stroke font.
#[test]
fn a_family_not_drawn_is_written_in_strokes() {
    let ink = board_text_ink(&string("AB", "TopSilkscreen", roboto())).unwrap();
    assert!(!ink.is_filled(), "{ink:?}");
}

/// Drawn glyphs are filled areas around the string's position.
#[test]
fn drawn_glyphs_are_filled_where_the_string_sits() {
    let text = drawn(string("O", "TopSilkscreen", roboto()));
    let ink = board_text_ink(&text).unwrap();
    let bounds = ink.bounds().unwrap();
    let centre = PointNm::from_mm(text.position, "t").unwrap();
    assert!(bounds.contains_point(centre), "{bounds:?}");
    let areas = areas(ink);
    assert_eq!(areas.len(), 1);
    assert_eq!(areas[0].holes.len(), 1, "the counter");
}

/// A quarter turn swaps the ink's width and height; the bottom side
/// mirrors it about the anchor.
#[test]
fn glyphs_turn_and_mirror_with_the_string() {
    let flat = drawn(string("L", "TopSilkscreen", roboto()));
    let mut turned = flat.clone();
    turned.rotation = 90.0;
    let (a, b) = (
        board_text_ink(&flat).unwrap().bounds().unwrap(),
        board_text_ink(&turned).unwrap().bounds().unwrap(),
    );
    assert!((a.width() - b.height()).abs() <= 4, "{a:?} {b:?}");
    let mut bottom = flat.clone();
    bottom.layer = "BottomSilkscreen".into();
    let c = board_text_ink(&bottom).unwrap().bounds().unwrap();
    let anchor = PointNm::from_mm(flat.position, "t").unwrap().x;
    assert!(
        (anchor - a.min.x - (c.max.x - anchor)).abs() <= 4,
        "{a:?} {c:?}"
    );
}

/// Inverted stroke text is its box, grown by the margin, less the pen's
/// strokes; its area is the box's less the ink's.
#[test]
fn inverted_stroke_text_is_its_box_less_the_strokes() {
    let face = BoardTextFace {
        inverted: true,
        inverted_margin: Some(0.5),
        ..Default::default()
    };
    let text = string("I", "TopSilkscreen", face);
    let filled = areas(board_text_ink(&text).unwrap());
    let box_mm2 = {
        let width = stroke_text_width_mm("I", 2.0) + text_stroke_width_mm(2.0) + 1.0;
        width * (2.0 + 1.0)
    };
    let area = area_mm2(&filled);
    assert!(
        area < box_mm2 && area > box_mm2 * 0.5,
        "{area} of {box_mm2}"
    );
    assert!(
        filled.iter().any(|a| !a.holes.is_empty()),
        "the stroke is cut out"
    );
}

/// Inverted TrueType text cuts its glyphs out of the box, the counter of
/// an "O" left filled.
#[test]
fn inverted_glyphs_are_cut_from_the_box() {
    let face = BoardTextFace {
        inverted: true,
        ..roboto()
    };
    let filled = areas(board_text_ink(&drawn(string("O", "TopSilkscreen", face))).unwrap());
    assert_eq!(filled.len(), 2, "the box less the ring, and the counter");
}

/// Filled copper text is held as one-ring pieces with the area of the ink.
#[test]
fn filled_copper_is_one_ring_pieces_of_the_same_area() {
    let text = drawn(string("OB", "TopCopper", roboto()));
    let ink = areas(board_text_ink(&text).unwrap());
    let shapes = crate::board_text_copper(&text).unwrap();
    let mut pieces_mm2 = 0.0;
    for shape in &shapes {
        let Shape::Polygon { ring, radius } = shape else {
            panic!("{shape:?}");
        };
        assert_eq!(*radius, 0);
        pieces_mm2 += twice_signed_area(ring).abs() as f64 / 2.0 / 1e12;
    }
    let ink_mm2 = area_mm2(&ink);
    assert!(
        (pieces_mm2 - ink_mm2).abs() < ink_mm2 * 1e-6,
        "{pieces_mm2} {ink_mm2}"
    );
    assert!(hole_free_pieces(&ink).iter().all(|p| p.holes.is_empty()));
}

/// Review #4383 item 5: a blank string has no ink, inverted or not, and
/// its copper agrees.
#[test]
fn a_blank_string_has_no_ink_even_inverted() {
    let inverted = BoardTextFace {
        inverted: true,
        ..Default::default()
    };
    for face in [BoardTextFace::default(), inverted, roboto()] {
        let text = string("  ", "TopCopper", face);
        assert_eq!(board_text_ink(&text), Ok(BoardTextInk::Filled(Vec::new())));
        assert!(crate::board_text_copper(&text).unwrap().is_empty());
    }
}

/// Review #4383 item 9: a margin out of its bounds is refused, never
/// drawn as plain strokes; the default and the bound itself draw.
#[test]
fn an_inverted_margin_out_of_bounds_is_refused() {
    let with_margin = |margin: Option<f64>| BoardTextFace {
        inverted: true,
        inverted_margin: margin,
        ..Default::default()
    };
    let max = signex_types::pcb_text_face::MAX_INVERTED_MARGIN_MM;
    for margin in [f64::NAN, -0.1, max + 0.1] {
        let text = string("A", "TopSilkscreen", with_margin(Some(margin)));
        assert!(board_text_ink(&text).is_err(), "{margin}");
    }
    for margin in [None, Some(0.0), Some(max)] {
        let text = string("A", "TopSilkscreen", with_margin(margin));
        assert!(board_text_ink(&text).unwrap().is_filled(), "{margin:?}");
    }
}

/// Review #4383 round 3, T1: the cheap refusal `update` asks of every
/// string says exactly what the ink refuses, with no geometry built.
#[test]
fn the_cheap_refusal_matches_the_inks() {
    let inverted = |margin: f64| BoardTextFace {
        inverted: true,
        inverted_margin: Some(margin),
        ..Default::default()
    };
    let mut turned = string("A", "TopSilkscreen", BoardTextFace::default());
    turned.rotation = f64::NAN;
    let cases = [
        string("A", "TopSilkscreen", inverted(500.0)),
        string("A", "TopSilkscreen", inverted(0.5)),
        string(" ", "TopSilkscreen", inverted(500.0)),
        string("A", "TopSilkscreen", BoardTextFace::default()),
        turned,
    ];
    for text in cases {
        let ink = board_text_ink(&text).err().map(|e| e.to_string());
        let refusal = board_text_refusal(&text).map(|e| e.to_string());
        assert_eq!(refusal, ink, "{:?}", text.text);
    }
}

/// Review #4383 round 4, U2: a string whose line reaches past the
/// coordinate range (an anchor near its edge, or a size it cannot hold) is
/// refused by the cheap checks, so Messages can say so, instead of drawing
/// nothing with no word; one well inside still draws.
#[test]
fn a_string_reaching_past_the_range_is_refused_up_front() {
    let edge_mm = (crate::units::MAX_ABS_NM / crate::units::NM_PER_MM) as f64;
    let at = |x: f64, y: f64, face: BoardTextFace| {
        let mut text = string("A LONG LINE OF TEXT", "TopSilkscreen", face);
        text.position = Point::new(x, y);
        text
    };
    let inverted = BoardTextFace {
        inverted: true,
        ..Default::default()
    };
    let mut huge = at(0.0, 0.0, BoardTextFace::default());
    huge.font_size = 1.0e12;
    for text in [
        at(edge_mm - 1.0, 0.0, BoardTextFace::default()),
        at(0.0, -(edge_mm - 1.0), inverted.clone()),
        huge,
    ] {
        let refusal = board_text_refusal(&text).map(|e| e.to_string());
        assert!(refusal.is_some(), "{:?} refused", text.position);
        assert_eq!(board_text_ink(&text).err().map(|e| e.to_string()), refusal);
    }
    let inside = at(edge_mm - 1_000.0, 0.0, inverted);
    assert!(board_text_refusal(&inside).is_none());
    assert!(board_text_ink(&inside).is_ok());
}

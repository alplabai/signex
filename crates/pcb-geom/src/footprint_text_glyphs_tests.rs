//! #4383: a footprint's designator and comment owe glyphs as a board string
//! does, and draw the one shape every output reads. The face is one the app
//! already ships; no font is added for the tests.

use std::sync::Arc;

use signex_types::pcb::{Footprint, PcbBoard, Point};
use signex_types::pcb_text_face::BoardTextFace;
use signex_types::property::PcbProperty;
use signex_types::schematic::HAlign;
use uuid::Uuid;

use super::*;
use crate::board_text_shape::BoardTextInk;
use crate::text::{BoardTextField, footprint_text};

const ROBOTO: &[u8] = include_bytes!("../../signex-app/assets/fonts/Roboto-Regular.ttf");
const FP: u128 = 7;

fn face() -> FaceBytes {
    FaceBytes::checked("assets/fonts/a.ttf", Arc::new(ROBOTO.to_vec()), 0).expect("a font")
}

fn designator(face: BoardTextFace) -> PcbProperty {
    PcbProperty {
        key: "Reference".into(),
        value: "R1".into(),
        position: Some(Point::new(0.0, 0.0)),
        layer: Some("TopSilkscreen".into()),
        font_size: Some(1.0),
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

fn board(property: PcbProperty) -> PcbBoard {
    let mut board = PcbBoard {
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
        texts: Vec::new(),
        unknown: Default::default(),
    };
    board.footprints.push(Footprint {
        uuid: Uuid::from_u128(FP),
        reference: "R1".into(),
        value: String::new(),
        footprint_id: String::new(),
        position: Point::new(10.0, 20.0),
        rotation: 0.0,
        layer: "TopCopper".into(),
        locked: false,
        pads: Vec::new(),
        graphics: Vec::new(),
        properties: vec![property],
        cutouts: Vec::new(),
        keepouts: Vec::new(),
        schematic_link: None,
        library_ref: None,
        component: Default::default(),
        unknown: Default::default(),
        unknown_columns: Default::default(),
    });
    board
}

fn drawn(board: &mut PcbBoard) {
    let face = face();
    let work = glyph_work(board, |_| FaceLookup::Ready(&face));
    put_glyphs(board, work.updates);
}

const TARGET: GlyphTarget = GlyphTarget::Footprint {
    footprint: Uuid::from_u128(FP),
    field: BoardTextField::Designator,
};

/// A designator in a family gets its glyphs, and its text inks them as
/// filled areas; a second pass owes nothing.
#[test]
fn a_designator_in_a_family_is_drawn_from_its_glyphs() {
    let mut board = board(designator(roboto()));
    let face = face();

    let work = glyph_work(&board, |_| FaceLookup::Ready(&face));
    assert_eq!(work.updates.len(), 1);
    assert_eq!(work.updates[0].0, TARGET);
    put_glyphs(&mut board, work.updates);

    let text = footprint_text(&board.footprints[0], BoardTextField::Designator)
        .expect("a designator")
        .expect("placed");
    assert!(text.glyphs.is_some() && text.is_filled());
    assert!(matches!(text.ink(), Ok(BoardTextInk::Filled(areas)) if !areas.is_empty()));
    let again = glyph_work(&board, |_| FaceLookup::Ready(&face));
    assert!(again.updates.is_empty(), "{:?}", again.updates);
}

/// A note names a footprint text by its designator and field.
#[test]
fn a_footprint_text_is_named_by_its_designator_and_field() {
    let board = board(designator(roboto()));
    assert_eq!(TARGET.label(&board), "R1 designator");
    assert_eq!(TARGET.family(&board), Some("Roboto"));
}

/// A hidden designator is not drawn, so it owes no glyphs.
#[test]
fn a_hidden_designator_owes_no_glyphs() {
    let board = board(PcbProperty {
        hidden: true,
        ..designator(roboto())
    });
    let face = face();
    let work = glyph_work(&board, |_| FaceLookup::Ready(&face));
    assert!(work.updates.is_empty() && work.wanted.is_empty());
}

/// A stroke designator inks the strokes it always drew, unchanged.
#[test]
fn a_stroke_designator_inks_its_old_strokes() {
    let board = board(designator(BoardTextFace::default()));
    let text = footprint_text(&board.footprints[0], BoardTextField::Designator)
        .expect("a designator")
        .expect("placed");
    assert!(!text.is_filled());
    let Ok(BoardTextInk::Strokes { strokes, .. }) = text.ink() else {
        panic!("strokes");
    };
    assert_eq!(strokes, text.strokes().expect("strokes"));
}

/// A left-justified designator's glyphs start at its anchor, as its strokes
/// do: the justification places the filled line too.
#[test]
fn a_left_justified_designators_glyphs_start_at_its_anchor() {
    let mut board = board(PcbProperty {
        justify: HAlign::Left,
        ..designator(roboto())
    });
    drawn(&mut board);
    let text = footprint_text(&board.footprints[0], BoardTextField::Designator)
        .expect("a designator")
        .expect("placed");
    let Ok(BoardTextInk::Filled(areas)) = text.ink() else {
        panic!("filled");
    };
    let anchor = text.placement.anchor.x;
    let xs: Vec<i64> = areas
        .iter()
        .flat_map(|a| a.outer.iter().map(|p| p.x))
        .collect();
    let tolerance = 100_000; // 0.1 mm of side bearing
    assert!(
        xs.iter().all(|&x| x >= anchor - tolerance),
        "{xs:?} {anchor}"
    );
    assert!(xs.iter().any(|&x| x > anchor + 300_000));
}

/// The centre of the box around `points`, from `anchor`, mm.
fn centre_from(anchor: crate::PointNm, points: impl Iterator<Item = crate::PointNm>) -> (f64, f64) {
    let (mut lo, mut hi) = ((i64::MAX, i64::MAX), (i64::MIN, i64::MIN));
    for p in points {
        lo = (lo.0.min(p.x), lo.1.min(p.y));
        hi = (hi.0.max(p.x), hi.1.max(p.y));
    }
    let mid = |a: i64, b: i64, at: i64| ((a + b) as f64 / 2.0 - at as f64) / 1e6;
    (mid(lo.0, hi.0, anchor.x), mid(lo.1, hi.1, anchor.y))
}

/// A designator on a bottom-side part, turned and left-justified, sits in
/// glyphs where its strokes sit: its box lies off the anchor the same way
/// (mirrored, turned and on the same side of the anchor) and as far.
#[test]
fn a_bottom_turned_left_justified_designators_glyphs_sit_where_its_strokes_do() {
    // A long line, so its run along the baseline is what sets the offset.
    let property = |face| PcbProperty {
        value: "R100000".into(),
        justify: HAlign::Left,
        layer: Some("BottomSilkscreen".into()),
        ..designator(face)
    };
    let place = |board: &mut PcbBoard| {
        board.footprints[0].layer = "BottomCopper".into();
        board.footprints[0].rotation = 30.0;
    };
    let mut glyphs = board(property(roboto()));
    place(&mut glyphs);
    drawn(&mut glyphs);
    let mut strokes = board(property(BoardTextFace::default()));
    place(&mut strokes);
    let text = |board: &PcbBoard| {
        footprint_text(&board.footprints[0], BoardTextField::Designator)
            .expect("a designator")
            .expect("placed")
    };
    let (glyph_text, stroke_text) = (text(&glyphs), text(&strokes));
    assert!(
        glyph_text.placement.mirrored,
        "a bottom-side text reads mirrored"
    );
    assert_eq!(glyph_text.placement, stroke_text.placement);
    let Ok(BoardTextInk::Filled(areas)) = glyph_text.ink() else {
        panic!("filled");
    };
    let at = glyph_text.placement.anchor;
    let g = centre_from(at, areas.iter().flat_map(|a| a.outer.iter().copied()));
    let s = centre_from(
        at,
        stroke_text
            .strokes()
            .expect("strokes")
            .into_iter()
            .flatten(),
    );
    let (gl, sl) = (g.0.hypot(g.1), s.0.hypot(s.1));
    assert!(gl > 0.2 && sl > 0.2, "both lie off the anchor: {g:?} {s:?}");
    let cos = (g.0 * s.0 + g.1 * s.1) / (gl * sl);
    assert!(cos > 0.95, "the same way off the anchor: {g:?} {s:?}");
    assert!((gl - sl).abs() < 0.5 * sl, "as far: {gl} {sl}");
}

/// An inverted TrueType designator is picked on its knockout's box, which
/// follows its ink (#4541): a descender reaches below the cap height.
#[test]
fn an_inverted_glyph_designator_is_picked_on_its_knockout() {
    let mut board = board(PcbProperty {
        value: "Jgy".into(),
        justify: HAlign::Left,
        ..designator(BoardTextFace {
            inverted: true,
            inverted_margin: Some(0.2),
            ..roboto()
        })
    });
    drawn(&mut board);
    let text = footprint_text(&board.footprints[0], BoardTextField::Designator)
        .expect("a designator")
        .expect("placed");
    let Ok(BoardTextInk::Filled(areas)) = text.ink() else {
        panic!("filled");
    };
    let inked =
        crate::RectNm::bounding(areas.iter().flat_map(|a| a.outer.iter().copied())).expect("ink");
    let picked = text.box_shape().expect("a box").aabb();
    let off = [
        picked.min.x - inked.min.x,
        picked.min.y - inked.min.y,
        picked.max.x - inked.max.x,
        picked.max.y - inked.max.y,
    ];
    assert!(off.iter().all(|d| d.abs() <= 2), "{picked:?} {inked:?}");
}

/// An inverted stroke designator is a filled box; its pick box takes the
/// margin.
#[test]
fn an_inverted_designator_is_a_box_and_picks_with_its_margin() {
    let plain = board(designator(BoardTextFace::default()));
    let inverted = board(designator(BoardTextFace {
        inverted: true,
        inverted_margin: Some(0.5),
        ..Default::default()
    }));
    let text_of = |board: &PcbBoard| {
        footprint_text(&board.footprints[0], BoardTextField::Designator)
            .expect("a designator")
            .expect("placed")
    };
    let (plain, inverted) = (text_of(&plain), text_of(&inverted));
    assert!(matches!(inverted.ink(), Ok(BoardTextInk::Filled(_))));
    let half_w = |text: &crate::text::FootprintText| match text.box_shape() {
        Ok(crate::shape::Shape::Rect { half_w, .. }) => half_w,
        other => panic!("{other:?}"),
    };
    assert_eq!(half_w(&inverted) - half_w(&plain), 500_000);
}

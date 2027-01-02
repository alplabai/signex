//! #4585: an inverted string with a saved box draws that box, centred on
//! its ink's bounds and turned and mirrored with it, instead of the ink
//! grown by the margin. The box is in the text's own frame: `width` along
//! the line, `height` across it.

use std::sync::Arc;

use signex_types::pcb::{BoardText, Point};
use signex_types::pcb_text_face::{
    BoardTextFace, DrawnGlyphs, GlyphRegion, GlyphSource, InvertedBox, MAX_INVERTED_BOX_MM,
};

use super::*;

/// `content` 2 mm high at (10, 20) on `layer`, inverted with a 0.5 mm
/// margin and a saved box, its glyphs given by hand: one ink rectangle
/// from x -0.5 to 0.3 mm and y -0.8 to 1.2 mm (y down) in the text's
/// frame, so its bounds' centre is (-0.1, 0.2).
fn hand_inked(layer: &str, saved: Option<InvertedBox>) -> BoardText {
    let face = BoardTextFace {
        font: Some("Demo".into()),
        inverted: true,
        inverted_margin: Some(0.5),
        inverted_box: saved,
        ..Default::default()
    };
    let mut text = BoardText {
        uuid: uuid::Uuid::from_u128(0x4585),
        text: "I".into(),
        position: Point::new(10.0, 20.0),
        layer: layer.into(),
        font_size: 2.0,
        rotation: 0.0,
        locked: false,
        face,
        mirrored: None,
        drawn_glyphs: None,
    };
    let ink = [(-0.5, -0.8), (0.3, -0.8), (0.3, 1.2), (-0.5, 1.2)];
    text.drawn_glyphs = Some(Arc::new(DrawnGlyphs {
        drawn_for: GlyphSource::of(&text).expect("a family"),
        regions: vec![GlyphRegion {
            outline: ink.iter().map(|&(x, y)| Point::new(x, y)).collect(),
            holes: Vec::new(),
        }],
        width_mm: 2.0,
        drawn_from: None,
        miss: None,
    }));
    text
}

/// A box larger than the ink: 3 mm along the line, 2.5 mm across it. In
/// the text's frame it runs x -1.6 to 1.4 and y -1.05 to 1.45.
const SAVED: InvertedBox = InvertedBox {
    width: 3.0,
    height: 2.5,
};

fn areas(text: &BoardText) -> Vec<Polygon> {
    match board_text_ink(text).unwrap() {
        BoardTextInk::Filled(areas) => areas,
        BoardTextInk::Strokes { .. } => panic!("strokes, not areas"),
    }
}

/// The board box of `text`'s inverted ink, mm: min x, min y, max x, max y.
fn knockout_mm(text: &BoardText) -> [f64; 4] {
    let bounds = board_text_ink(text).unwrap().bounds().unwrap();
    [bounds.min.x, bounds.min.y, bounds.max.x, bounds.max.y].map(nm_to_mm)
}

fn assert_box(got: [f64; 4], want: [f64; 4]) {
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() < 1e-6, "{got:?} against {want:?}");
    }
}

fn area_mm2(areas: &[Polygon]) -> f64 {
    let twice: i128 = areas.iter().map(Polygon::twice_area).sum();
    twice as f64 / 2.0 / 1e12
}

/// Flat, the knockout is the saved box centred on the ink's bounds
/// (10 - 0.1, 20 + 0.2): x 8.4 to 11.4, y 18.95 to 21.45, not the ink
/// grown by the margin (x 9.0 to 10.8, y 18.7 to 21.7). It is the box less
/// the ink: 7.5 - 1.6 mm2.
#[test]
fn the_knockout_is_the_saved_box_centred_on_the_ink() {
    let text = hand_inked("TopSilkscreen", Some(SAVED));
    assert_box(knockout_mm(&text), [8.4, 18.95, 11.4, 21.45]);
    let area = area_mm2(&areas(&text));
    assert!((area - 5.9).abs() < 1e-6, "{area}");
    let grown = hand_inked("TopSilkscreen", None);
    assert_box(knockout_mm(&grown), [9.0, 18.7, 10.8, 21.7]);
}

/// At 90 degrees a point `along` the line and `down` from it is placed at
/// x = X - down, y = Y + along: x 10 - 1.45 to 10 + 1.05, y 20 - 1.6 to
/// 20 + 1.4. The box's width runs along the line, so it turns with it.
#[test]
fn a_turned_knockout_is_the_saved_box_turned() {
    let mut text = hand_inked("TopSilkscreen", Some(SAVED));
    text.rotation = 90.0;
    assert_box(knockout_mm(&text), [8.55, 18.4, 11.05, 21.4]);
}

/// A bottom string mirrors `along` first: the box runs -1.4 to 1.6 along
/// the line, so x 8.6 to 11.6 flat, and y 18.6 to 21.6 at 90 degrees.
#[test]
fn a_mirrored_bottom_knockout_is_the_saved_box_mirrored() {
    let mut text = hand_inked("BottomSilkscreen", Some(SAVED));
    assert_box(knockout_mm(&text), [8.6, 18.95, 11.6, 21.45]);
    text.rotation = 90.0;
    assert_box(knockout_mm(&text), [8.55, 18.6, 11.05, 21.6]);
}

/// A saved box smaller than the ink plus the margin is drawn as given, as
/// the source's knockout is: a box 0.4 mm along the line (narrower than
/// the 0.8 mm ink) and 3 mm across it (x -0.3 to 0.1, y -1.3 to 1.7 in
/// the text's frame) keeps only its two ends past the ink, y -1.3 to -0.8
/// and 1.2 to 1.7. The ink outside the box, left and right of it, is not
/// drawn at all: the string still draws the saved box, not a larger one.
#[test]
fn a_saved_box_smaller_than_the_ink_is_drawn_as_given() {
    let narrow = InvertedBox {
        width: 0.4,
        height: 3.0,
    };
    let text = hand_inked("TopSilkscreen", Some(narrow));
    assert_box(knockout_mm(&text), [9.7, 18.7, 10.1, 21.7]);
    let pieces = areas(&text);
    assert_eq!(pieces.len(), 2, "{pieces:?}");
    let area = area_mm2(&pieces);
    assert!((area - 0.4).abs() < 1e-6, "{area}");
}

/// Stroke text takes the saved box too, centred on its strokes' bounds,
/// the pen's width included.
#[test]
fn an_inverted_stroke_string_takes_its_saved_box() {
    let mut text = hand_inked("TopSilkscreen", Some(SAVED));
    text.drawn_glyphs = None;
    text.face.font = None;
    let plain = BoardText {
        face: BoardTextFace::default(),
        ..text.clone()
    };
    let inked = board_text_ink(&plain).unwrap().bounds().unwrap();
    let (cx, cy) = (
        nm_to_mm(inked.min.x + inked.max.x) / 2.0,
        nm_to_mm(inked.min.y + inked.max.y) / 2.0,
    );
    let got = knockout_mm(&text);
    let want = [cx - 1.5, cy - 1.25, cx + 1.5, cy + 1.25];
    for (g, w) in got.iter().zip(want) {
        // The pen's round ends are cut into steps: a micron at most.
        assert!((g - w).abs() < 1e-3, "{got:?} against {want:?}");
    }
}

/// The pick index keeps the saved box, flat, turned and mirrored, stroke
/// or TrueType, so a click lands where the box is drawn.
#[test]
fn a_saved_boxs_hit_box_is_the_box() {
    for (layer, rotation, stroke) in [
        ("TopSilkscreen", 0.0, false),
        ("BottomSilkscreen", 90.0, false),
        ("TopSilkscreen", 30.0, false),
        ("TopSilkscreen", 0.0, true),
        ("BottomSilkscreen", 90.0, true),
    ] {
        let mut text = hand_inked(layer, Some(SAVED));
        text.rotation = rotation;
        if stroke {
            text.drawn_glyphs = None;
            text.face.font = None;
        }
        let hit = crate::text_shape(&text).unwrap().aabb();
        let drawn = board_text_ink(&text).unwrap().bounds().unwrap();
        for (h, d) in [
            (hit.min.x, drawn.min.x),
            (hit.min.y, drawn.min.y),
            (hit.max.x, drawn.max.x),
            (hit.max.y, drawn.max.y),
        ] {
            assert!((h - d).abs() <= 2, "{layer} {rotation}: {hit:?} {drawn:?}");
        }
    }
}

/// A saved box with a side that is not finite, not above 0 or past
/// [`MAX_INVERTED_BOX_MM`] is refused by the cheap check and the ink
/// alike, never drawn as the margin box; the bound itself draws.
#[test]
fn a_saved_box_out_of_bounds_is_refused() {
    let sized = |width: f64, height: f64| InvertedBox { width, height };
    for saved in [
        sized(0.0, 1.0),
        sized(1.0, -1.0),
        sized(f64::NAN, 1.0),
        sized(1.0, f64::INFINITY),
        sized(MAX_INVERTED_BOX_MM + 1.0, 1.0),
    ] {
        let text = hand_inked("TopSilkscreen", Some(saved));
        let refusal = board_text_refusal(&text).map(|e| e.to_string());
        assert!(refusal.is_some(), "{saved:?}");
        assert_eq!(board_text_ink(&text).err().map(|e| e.to_string()), refusal);
    }
    let text = hand_inked("TopSilkscreen", Some(sized(MAX_INVERTED_BOX_MM, 1.0)));
    assert!(board_text_ink(&text).unwrap().is_filled());
}

/// Review #4585, 1: a saved box the ink refuses gives no pick box either,
/// stroke or TrueType, so a string that draws nothing cannot be clicked.
#[test]
fn a_refused_saved_box_has_no_pick_box() {
    for width in [-1.0, 0.0] {
        for stroke in [false, true] {
            let saved = InvertedBox { width, ..SAVED };
            let mut text = hand_inked("TopSilkscreen", Some(saved));
            if stroke {
                text.drawn_glyphs = None;
                text.face.font = None;
            }
            assert!(board_text_ink(&text).is_err(), "{width} {stroke}");
            assert!(crate::text_shape(&text).is_err(), "{width} {stroke}");
        }
    }
}

/// A box saved on a string that is not inverted changes nothing: it is
/// still its glyphs.
#[test]
fn a_saved_box_on_a_string_not_inverted_is_ignored() {
    let mut boxed = hand_inked("TopSilkscreen", Some(SAVED));
    boxed.face.inverted = false;
    let mut plain = boxed.clone();
    plain.face.inverted_box = None;
    assert_eq!(board_text_ink(&boxed), board_text_ink(&plain));
    assert_eq!(crate::text_shape(&boxed), crate::text_shape(&plain));
}

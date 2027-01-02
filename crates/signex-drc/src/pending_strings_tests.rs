//! #4383: a TrueType board string whose glyphs are not worked out leaves
//! the run incomplete; one drawn, or said to be in the stroke font, does
//! not.

use std::sync::Arc;

use signex_types::pcb::PcbBoard;
use signex_types::pcb_text_face::{DrawnGlyphs, GlyphMiss, GlyphSource};

use super::findings::run_is_complete;
use super::tests::board;
use super::*;

/// A board with one TrueType string on `layer`, its glyph pass saying
/// `miss` (None: no pass has run).
fn with_string(layer: &str, miss: Option<GlyphMiss>) -> PcbBoard {
    let mut b = board(vec![], vec![], vec![]);
    let mut text = super::drawn_copper_tests::string(layer, 0.0);
    text.face.font = Some("Roboto".into());
    text.drawn_glyphs = miss.map(|miss| {
        let source = GlyphSource::of(&text).expect("a TrueType string");
        Arc::new(DrawnGlyphs::missed(source, miss))
    });
    b.texts.push(text);
    b
}

fn checked(layer: &str, miss: Option<GlyphMiss>) -> DrcReport {
    run(&with_string(layer, miss), &DrcRules::new(200_000))
}

#[test]
fn a_string_without_glyphs_leaves_the_run_incomplete() {
    for miss in [None, Some(GlyphMiss::FontsLoading)] {
        for layer in ["TopCopper", "TopSilkscreen", "BottomSolderMask"] {
            let report = checked(layer, miss.clone());
            assert_eq!(report.pending_strings, 1, "{layer} {miss:?}");
            // A string on the mask is also one the mask checks do not read
            // (#4408), and is still counted once.
            let on_mask = usize::from(layer.ends_with("SolderMask"));
            assert_eq!(report.mask_strings.len(), on_mask);
            assert_eq!(report.items_not_checked(), 1);
            assert!(!run_is_complete(&report) && !report.is_clean());
        }
    }
}

/// #4582: a footprint's free text in a TrueType family with no glyphs yet
/// leaves the run incomplete as a board string does.
#[test]
fn a_free_text_without_glyphs_leaves_the_run_incomplete() {
    let mut part = super::tests::footprint(1, vec![]);
    part.graphics.push(signex_types::pcb::FpGraphic {
        graphic_type: "text".into(),
        layer: "TopSilkscreen".into(),
        width: 0.0,
        start: None,
        end: None,
        center: None,
        mid: None,
        radius: 0.0,
        points: Vec::new(),
        text: "J5".into(),
        font_size: 1.0,
        position: Some(signex_types::pcb::Point::new(1.0, 0.0)),
        rotation: 0.0,
        fill: String::new(),
        text_style: Default::default(),
    });
    part.graphics[0].text_style.face.font = Some("Roboto".into());
    let report = run(&board(vec![part], vec![], vec![]), &DrcRules::new(200_000));
    assert_eq!(report.pending_strings, 1);
    assert!(!run_is_complete(&report));
}

#[test]
fn a_string_said_to_be_in_the_stroke_font_is_checked() {
    let report = checked("TopCopper", Some(GlyphMiss::NotInProject));
    assert_eq!(report.pending_strings, 0);
    assert!(report.is_clean());
}

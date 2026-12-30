//! #4409: a board string in the stroke font is measured on the silkscreen
//! by the pen strokes it prints, as on copper, not by a box narrower than
//! its glyphs.

use std::sync::Arc;

use signex_types::pcb::{PadType, PcbBoard, Point};
use signex_types::pcb_text_face::{DrawnGlyphs, GlyphMiss, GlyphSource};

use super::filled_drawing_tests::report_with;
use super::tests::{board, footprint, pad};
use super::*;

/// A 1 x 1 mm top pad at the origin and `SIGNEX1234`, 1 mm high, centred
/// at x = -4 on the top silkscreen. The stroke font writes it 7.25 mm long
/// and the pen is 0.15 mm wide, so its ink ends at x = -0.3, over the pad's
/// left edge at -0.5. The old measure, 0.6 mm a character, ended it at -1.0.
fn string_near_a_pad() -> PcbBoard {
    let land = pad(1, (0.0, 0.0), 1, PadType::Smd, "TopCopper");
    let mut b = board(vec![footprint(1, vec![land])], vec![], vec![]);
    let mut text = super::drawn_copper_tests::string("TopSilkscreen", 0.0);
    text.text = "SIGNEX1234".into();
    text.position = Point::new(-4.0, 0.0);
    b.texts.push(text);
    b
}

fn silk_to_pad(b: &PcbBoard) -> usize {
    report_with(b, Limit::MinSilkToPad(150_000)).count(ViolationKind::SilkToPad)
}

#[test]
fn a_stroke_strings_printed_end_over_a_pad_is_a_silk_finding() {
    let b = string_near_a_pad();
    assert_eq!(silk_to_pad(&b), 1);
    // Control: 1 mm further left its ink ends at x = -1.3, 0.8 mm clear.
    let mut clear = b.clone();
    clear.texts[0].position.x = -5.0;
    assert_eq!(silk_to_pad(&clear), 0);
}

/// A string whose TrueType family the project lacks is written in the
/// stroke font, so it is measured by the same strokes.
#[test]
fn a_truetype_string_written_in_the_stroke_font_is_measured_by_its_strokes() {
    let mut b = string_near_a_pad();
    let text = &mut b.texts[0];
    text.face.font = Some("Sans".into());
    let source = GlyphSource::of(text).expect("a TrueType string");
    text.drawn_glyphs = Some(Arc::new(DrawnGlyphs::missed(
        source,
        GlyphMiss::NotInProject,
    )));
    assert!(text.glyphs().is_none() && !text.glyphs_pending());
    let report = report_with(&b, Limit::MinSilkToPad(150_000));
    assert_eq!(report.pending_strings, 0);
    assert_eq!(report.count(ViolationKind::SilkToPad), 1);
}

/// The same string turned a quarter, centred at y = -4: its line runs along
/// y from -7.7 to -0.3, over the pad's edge at y = -0.5 either way it turns.
/// The old turned box ended at y = -1.0.
#[test]
fn a_turned_stroke_strings_printed_end_over_a_pad_is_a_silk_finding() {
    let mut b = string_near_a_pad();
    b.texts[0].position = Point::new(0.0, -4.0);
    b.texts[0].rotation = 90.0;
    assert_eq!(silk_to_pad(&b), 1);
    let mut clear = b.clone();
    clear.texts[0].position.y = -5.0;
    assert_eq!(silk_to_pad(&clear), 0);
}

/// On the bottom silkscreen the string is mirrored about its anchor, so its
/// ink still ends at x = -0.3: over a bottom pad, a finding; over a top pad
/// only, none, since the two are on different sides.
#[test]
fn a_bottom_stroke_strings_printed_end_over_a_bottom_pad_is_a_silk_finding() {
    let mut b = string_near_a_pad();
    b.texts[0].layer = "BottomSilkscreen".into();
    assert_eq!(silk_to_pad(&b), 0, "the pad is on the top");
    b.footprints[0].pads[0].layers = vec!["BottomCopper".into()];
    assert_eq!(silk_to_pad(&b), 1);
    let mut clear = b.clone();
    clear.texts[0].position.x = -5.0;
    assert_eq!(silk_to_pad(&clear), 0);
}

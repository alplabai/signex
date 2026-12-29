//! #4324: a filled board drawing on a silkscreen or solder mask layer whose
//! check is on leaves the run incomplete, as the check reads no drawing's
//! area there; the Gerber writes it.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::Map;
use signex_i18n::{I18n, RenderTranslatable};
use signex_types::pcb::{BoardGraphic, PadType, PcbBoard, Point};
use signex_types::pcb_layer::{PcbLayer, TechnicalLayer};
use signex_types::pcb_text_face::{DrawnGlyphs, GlyphRegion, GlyphSource};
use signex_types::violation::Severity;

use super::findings::{NoteLevel, check_report, run_is_complete, run_notes_by_level};
use super::tests::{board, footprint, id, pad};
use super::*;

/// A 1 x 1 mm pad of U1 at the origin under a 6 x 6 mm rectangle on
/// `layer`, `filled` or not.
fn pad_under_rect(layer: &str, filled: bool) -> PcbBoard {
    let land = pad(1, (0.0, 0.0), 1, PadType::Smd, "TopCopper");
    let mut b = board(vec![footprint(1, vec![land])], vec![], vec![]);
    b.graphics.push(BoardGraphic {
        uuid: id(60),
        graphic_type: "rect".into(),
        layer: layer.into(),
        width: 0.2,
        start: Some(Point::new(-3.0, -3.0)),
        end: Some(Point::new(3.0, 3.0)),
        center: None,
        radius: 0.0,
        points: Vec::new(),
        text: String::new(),
        font_size: 0.0,
        locked: false,
        end_cap: Default::default(),
        filled,
    });
    b
}

/// A run of `b` with one board-wide rule setting `limit`.
fn report_with(b: &PcbBoard, limit: Limit) -> DrcReport {
    let rule = UserRule {
        name: "off-copper".into(),
        severity: Severity::Error,
        message: None,
        nets: NetScope::Board,
        layers: None,
        pair: None,
        limits: vec![limit],
    };
    run(
        b,
        &DrcRules::new(200_000).with_user_rules(b, &[], vec![rule]),
    )
}

/// The printed box is 7.8 mm wide, so its end covers 0.4 mm of the pad.
#[test]
fn probe_an_inverted_strings_box_over_a_pad_is_a_silk_finding() {
    let land = pad(1, (0.0, 0.0), 1, PadType::Smd, "TopCopper");
    let mut b = board(vec![footprint(1, vec![land])], vec![], vec![]);
    let mut text = super::drawn_copper_tests::string("TopSilkscreen", 0.0);
    text.text = "SIGNEX1234".into();
    text.position = Point::new(-4.0, 0.0);
    text.face.inverted = true;
    b.texts.push(text);
    let near = |x: f64| {
        let mut moved = b.clone();
        moved.texts[0].position.x = x;
        report_with(&moved, Limit::MinSilkToPad(150_000))
            .violations
            .len()
    };
    assert!(near(-3.0) > 0, "control: the check runs");
    let report = report_with(&b, Limit::MinSilkToPad(150_000));
    assert!(
        !report.violations.is_empty() || !run_is_complete(&report),
        "no finding, and the run is complete"
    );
}

/// TrueType silkscreen is measured by its filled outlines: ink below the
/// line's box is found, and box no outline fills is not (#4383).
#[test]
fn a_truetype_string_is_measured_by_its_outlines() {
    let land = pad(1, (0.0, 0.0), 1, PadType::Smd, "TopCopper");
    let mut b = board(vec![footprint(1, vec![land])], vec![], vec![]);
    let mut text = super::drawn_copper_tests::string("TopSilkscreen", -1.5);
    text.position.x = 0.0;
    text.face.font = Some("Sans".into());
    let bar = |top: f64, bottom: f64| {
        let mut drawn = text.clone();
        drawn.drawn_glyphs = Some(Arc::new(DrawnGlyphs {
            drawn_for: GlyphSource::of(&text).expect("a family"),
            regions: vec![GlyphRegion {
                outline: vec![
                    Point::new(-0.2, top),
                    Point::new(0.2, top),
                    Point::new(0.2, bottom),
                    Point::new(-0.2, bottom),
                ],
                holes: Vec::new(),
            }],
            width_mm: 1.0,
            drawn_from: None,
            miss: None,
        }));
        drawn
    };
    let found = |b: &PcbBoard| {
        report_with(b, Limit::MinSilkToPad(150_000))
            .violations
            .len()
    };
    // Down to y = -0.3, over the pad's top edge at -0.5.
    b.texts.push(bar(-0.5, 1.2));
    assert_eq!(found(&b), 1);
    // The string now sits on the pad, its only ink 2 mm above it.
    b.texts[0] = bar(-2.5, -2.0);
    b.texts[0].position.y = 0.0;
    assert_eq!(found(&b), 0);
}

/// The run's incomplete notes, in en-US.
fn incomplete(report: &DrcReport) -> Vec<String> {
    (run_notes_by_level(report).into_iter())
        .filter(|(level, _)| *level == NoteLevel::Incomplete)
        .map(|(_, note)| note.render_en_us())
        .collect()
}

fn on(technical: TechnicalLayer) -> UncheckedFills {
    UncheckedFills {
        layer: PcbLayer::Technical(technical),
        count: 1,
    }
}

/// The review's example: no finding, but the run is not complete and
/// `check_drc` gives the gap its code.
#[test]
fn a_filled_silkscreen_block_over_a_pad_leaves_the_run_incomplete() {
    let b = pad_under_rect("TopSilkscreen", true);
    let report = report_with(&b, Limit::MinSilkToPad(150_000));
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    assert_eq!(report.unchecked_fills, [on(TechnicalLayer::SilkscreenTop)]);
    assert!(!run_is_complete(&report));
    assert!(!report.is_clean());
    assert_eq!(report.items_not_checked(), 1);
    let said = incomplete(&report);
    let named = |note: &String| note.contains("filled") && note.contains("TopSilkscreen");
    assert_eq!(
        said.iter().filter(|note| named(note)).count(),
        1,
        "{said:?}"
    );
    let check = check_report(
        &report,
        &b,
        &BTreeMap::new(),
        "/p/board.snxpcb",
        Vec::new(),
        Map::new(),
        &*I18n::en_us(),
    );
    let code = "drc-note-filled-drawing-not-checked";
    assert!(
        check.gaps.iter().any(|gap| gap.code == code),
        "{:?}",
        check.gaps
    );
}

#[test]
fn the_same_rectangle_unfilled_is_checked_by_its_outline() {
    let b = pad_under_rect("TopSilkscreen", false);
    let report = report_with(&b, Limit::MinSilkToPad(150_000));
    assert!(report.unchecked_fills.is_empty());
    assert!(run_is_complete(&report), "{:?}", incomplete(&report));
}

/// No silkscreen limit is on: nothing on that layer goes unmeasured.
#[test]
fn a_filled_drawing_on_a_layer_whose_limit_is_off_gives_no_note() {
    let b = pad_under_rect("TopSilkscreen", true);
    let report = report_with(&b, Limit::MinMaskSliver(100_000));
    assert!(report.unchecked_fills.is_empty());
    assert!(run_is_complete(&report), "{:?}", incomplete(&report));
}

/// The mask sliver check reads pads, vias and tracks only.
#[test]
fn a_filled_mask_opening_leaves_the_run_incomplete_when_slivers_are_checked() {
    let b = pad_under_rect("BottomSolderMask", true);
    let report = report_with(&b, Limit::MinMaskSliver(100_000));
    assert_eq!(
        report.unchecked_fills,
        [on(TechnicalLayer::SolderMaskBottom)]
    );
    assert!(!run_is_complete(&report));
    let said = incomplete(&report);
    assert!(
        said.iter().any(|note| note.contains("BottomSolderMask")),
        "{said:?}"
    );
    let silk_only = report_with(&b, Limit::MinSilkToPad(150_000));
    assert!(silk_only.unchecked_fills.is_empty());
}

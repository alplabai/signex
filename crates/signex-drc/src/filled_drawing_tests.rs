//! #4326: a filled drawing (#4324) is measured by its area: a silkscreen
//! block over a pad is silkscreen on the pad though its outline is clear,
//! and a filled solder mask area is a mask opening the sliver check sees.
//! The same drawings unfilled are measured by their stroke, as before.

use std::sync::Arc;

use signex_types::pcb::{BoardGraphic, PadType, PcbBoard, Point};
use signex_types::pcb_pad_mask::MaskValue;
use signex_types::pcb_text_face::{DrawnGlyphs, GlyphRegion, GlyphSource};
use signex_types::violation::Severity;

use super::findings::run_is_complete;
use super::tests::{board, footprint, id, pad};
use super::*;

/// U1 with one 1 x 1 mm surface pad at the origin, and a board rectangle on
/// `layer` from `a` to `b`, `filled` or not.
fn with_rect(layer: &str, a: (f64, f64), b: (f64, f64), width: f64, filled: bool) -> PcbBoard {
    let mut copper = pad(1, (0.0, 0.0), 1, PadType::Smd, "TopCopper");
    // Its mask opening is the pad itself, whatever the board's default.
    copper.mask.solder = Some(MaskValue::Length { mm: 0.0 });
    let mut board = board(vec![footprint(1, vec![copper])], vec![], vec![]);
    board.graphics.push(BoardGraphic {
        uuid: id(70),
        graphic_type: "rect".into(),
        layer: layer.into(),
        width,
        start: Some(Point::new(a.0, a.1)),
        end: Some(Point::new(b.0, b.1)),
        center: None,
        radius: 0.0,
        points: Vec::new(),
        text: String::new(),
        font_size: 0.0,
        locked: false,
        end_cap: Default::default(),
        filled,
    });
    board
}

fn kinds_with(b: &PcbBoard, limit: Limit) -> Vec<ViolationKind> {
    (report_with(b, limit).violations.into_iter())
        .map(|v| v.kind)
        .collect()
}

/// A run of `b` with one board-wide rule setting `limit`.
pub(super) fn report_with(b: &PcbBoard, limit: Limit) -> DrcReport {
    let rule = UserRule {
        name: "limit".into(),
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

/// A filled drawing on a checked layer is measured, not a gap: clear of
/// the pad, the run is complete and clean (the stopgap of #4324 that left
/// such a run incomplete is replaced by this measure).
fn assert_complete_and_clean(report: &DrcReport) {
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    assert!(run_is_complete(report), "{report:?}");
    assert!(report.is_clean(), "{report:?}");
    assert_eq!(report.items_not_checked(), 0);
}

/// A filled silkscreen block 1.45 mm from the pad, under a 0.2 mm
/// silk-to-pad limit.
#[test]
fn a_filled_silk_block_clear_of_pads_leaves_the_run_complete_and_clean() {
    let block = with_rect("TopSilkscreen", (2.0, -1.0), (4.0, 1.0), 0.1, true);
    assert_complete_and_clean(&report_with(&block, Limit::MinSilkToPad(200_000)));
}

/// A filled solder mask area 2.5 mm from the pad's opening, under a 0.1 mm
/// sliver limit: no strip of mask between them.
#[test]
fn a_filled_mask_area_that_makes_no_sliver_leaves_the_run_clean() {
    let area = with_rect("TopSolderMask", (3.0, -0.5), (4.0, 0.5), 0.0, true);
    assert_complete_and_clean(&report_with(&area, Limit::MinMaskSliver(100_000)));
}

/// A 6 x 6 mm silkscreen block centred on the pad: its outline is 2.5 mm
/// from the pad, its area covers it.
#[test]
fn a_filled_silk_block_over_a_pad_is_found_though_its_outline_is_clear() {
    let block = |filled| with_rect("TopSilkscreen", (-3.0, -3.0), (3.0, 3.0), 0.1, filled);
    let limit = Limit::MinSilkToPad(200_000);
    let filled = kinds_with(&block(true), limit);
    assert!(filled.contains(&ViolationKind::SilkToPad), "{filled:?}");
    let outline = kinds_with(&block(false), limit);
    assert!(!outline.contains(&ViolationKind::SilkToPad), "{outline:?}");
}

/// A filled solder mask area 0.05 mm from the pad's opening leaves a strip
/// of mask under a 0.1 mm sliver rule; the same rectangle unfilled opens
/// nothing.
#[test]
fn a_filled_mask_area_makes_a_sliver_with_a_pad_opening() {
    let area = |filled| with_rect("TopSolderMask", (0.55, -0.5), (2.0, 0.5), 0.0, filled);
    let limit = Limit::MinMaskSliver(100_000);
    let filled = kinds_with(&area(true), limit);
    assert!(filled.contains(&ViolationKind::MaskSliver), "{filled:?}");
    let outline = kinds_with(&area(false), limit);
    assert!(!outline.contains(&ViolationKind::MaskSliver), "{outline:?}");
}

fn rev4369_poly(mut b: PcbBoard, pts: &[(f64, f64)]) -> PcbBoard {
    let g = &mut b.graphics[0];
    g.graphic_type = "poly".into();
    g.start = None;
    g.end = None;
    g.points = pts.iter().map(|p| Point::new(p.0, p.1)).collect();
    b
}

#[test]
fn rev4369_filled_board_polygon_on_silk() {
    let b = rev4369_poly(
        with_rect("TopSilkscreen", (0.0, 0.0), (0.0, 0.0), 0.1, true),
        &[(-3.0, -3.0), (3.0, -3.0), (3.0, 3.0), (-3.0, 3.0)],
    );
    let r = report_with(&b, Limit::MinSilkToPad(200_000));
    assert!(
        !r.violations.is_empty() || !run_is_complete(&r),
        "clean {} complete {}",
        r.is_clean(),
        run_is_complete(&r)
    );
}

#[test]
fn rev4369_filled_board_polygon_on_mask() {
    let b = rev4369_poly(
        with_rect("TopSolderMask", (0.0, 0.0), (0.0, 0.0), 0.0, true),
        &[(0.55, -0.5), (2.0, -0.5), (2.0, 0.5), (0.55, 0.5)],
    );
    let r = report_with(&b, Limit::MinMaskSliver(100_000));
    assert!(
        !r.violations.is_empty() || !run_is_complete(&r),
        "clean {} complete {}",
        r.is_clean(),
        run_is_complete(&r)
    );
}

fn rev4369_keyhole(p: signex_types::pcb::Pad) -> PcbBoard {
    let ring = [
        (-3., -3.),
        (3., -3.),
        (3., 3.),
        (-3., 3.),
        (-3., -3.),
        (-1., -1.),
        (-1., 1.),
        (1., 1.),
        (1., -1.),
        (-1., -1.),
    ];
    let points: Vec<_> = ring
        .iter()
        .map(|(x, y): &(f64, f64)| serde_json::json!({"x": x, "y": y}))
        .collect();
    let mut logo = footprint(2, vec![]);
    logo.graphics.push(
        serde_json::from_value(serde_json::json!({
            "graphic_type": "poly", "layer": "TopSilkscreen", "width": 0.0, "points": points, "fill": "solid"
        }))
        .expect("a footprint drawing"),
    );
    board(vec![footprint(1, vec![p]), logo], vec![], vec![])
}

#[test]
fn rev4369_pad_in_the_window_is_clear() {
    let clear = pad(1, (0.0, 0.0), 1, PadType::Smd, "TopCopper");
    let r = report_with(&rev4369_keyhole(clear), Limit::MinSilkToPad(150_000));
    assert!(r.violations.is_empty(), "{:?}", r.violations);
}

#[test]
fn rev4369_round_pad_under_the_ink_is_found() {
    let mut covered = pad(1, (2.0, 0.1), 1, PadType::Smd, "TopCopper");
    covered.shape = signex_types::pcb::PadShape::Circle;
    covered.size = Point::new(0.6, 0.6);
    let r = report_with(&rev4369_keyhole(covered), Limit::MinSilkToPad(150_000));
    assert!(
        !r.violations.is_empty(),
        "clean {} complete {}",
        r.is_clean(),
        run_is_complete(&r)
    );
}

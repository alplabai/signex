//! #4335: a pad whose paste or mask opening cannot be built (#4328: a
//! trapezoid whose expansion shrinks it past what its edge delta allows)
//! is refused by the fabrication outputs, so the run names the opening and
//! its pad and is not clean. Before, the run was clean and the mask and
//! silkscreen checks skipped the opening without a word.

use signex_i18n::RenderTranslatable;
use signex_types::pcb::{Pad, PadShape, PadType, PcbBoard, Point};
use signex_types::pcb_layer::BoardSide;
use signex_types::pcb_pad_mask::{MaskKind, MaskValue};
use signex_types::pcb_pad_shape::PadShapeFault;

use super::findings::{NoteLevel, run_notes_by_level};
use super::tests::{board, footprint, id, pad};
use super::*;

/// U1 with pad 1 a 1.0 x 1.2 mm trapezoid whose narrow edge is 0.1 mm
/// (delta 1.8 mm), its own solder and paste expansion `mm`.
fn with_trapezoid(mm: f64) -> PcbBoard {
    let trapezoid = Pad {
        shape: PadShape::Trapezoid,
        size: Point::new(1.0, 1.2),
        trapezoid_delta: Point::new(1.8, 0.0),
        ..pad(1, (0.0, 0.0), 1, PadType::Smd, "TopCopper")
    };
    let mut b = board(vec![footprint(1, vec![trapezoid])], vec![], vec![]);
    b.footprints[0].pads[0].mask.paste = Some(MaskValue::Length { mm });
    b.footprints[0].pads[0].mask.solder = Some(MaskValue::Length { mm });
    b
}

fn report_of(b: &PcbBoard) -> DrcReport {
    run(b, &DrcRules::new(200_000))
}

/// The run's incomplete notes, in en-US.
fn incomplete(report: &DrcReport) -> Vec<String> {
    (run_notes_by_level(report).into_iter())
        .filter(|(level, _)| *level == NoteLevel::Incomplete)
        .map(|(_, note)| note.render_en_us())
        .collect()
}

/// The #4328 repro: the run names each opening that cannot be built, with
/// its pad, and is not clean; the mask check's opening is named once, as
/// that opening, not also as an item it could not measure.
#[test]
fn an_opening_that_cannot_be_built_leaves_the_run_not_clean_and_names_it() {
    let report = report_of(&with_trapezoid(-0.05));
    let opening = |kind| UnbuildableOpening {
        pad: id(1),
        designator: Some("U1".into()),
        number: "1".into(),
        kind,
        side: BoardSide::Top,
        fault: PadShapeFault::DeltaTooWide,
    };
    assert_eq!(
        report.unbuildable_openings,
        [opening(MaskKind::Solder), opening(MaskKind::Paste)]
    );
    assert!(!report.is_clean());
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    assert_eq!(report.items_not_checked(), 2);
    let said = incomplete(&report);
    let paste = (said.iter()).filter(|note| {
        note.contains("paste opening") && note.contains("U1") && note.contains("cannot be built")
    });
    assert_eq!(paste.count(), 1, "{said:?}");
}

/// When both apply, the openings that cannot be built (#4335) are listed
/// before the items on an unknown layer name (#4341): both count among the
/// items not checked, and the incomplete notes name the openings first.
#[test]
fn openings_are_named_before_items_on_an_unknown_layer_name() {
    let mut b = with_trapezoid(-0.05);
    b.segments.push(super::tests::track(
        9,
        (5.0, 0.0),
        (8.0, 0.0),
        1,
        "Inner01Copper",
    ));
    let report = report_of(&b);
    assert_eq!(report.unbuildable_openings.len(), 2);
    assert_eq!(
        report.unknown_layers.len(),
        1,
        "{:?}",
        report.unknown_layers
    );
    assert_eq!(report.items_not_checked(), 3);
    assert!(!report.is_clean());

    let said = incomplete(&report);
    let opening = said.iter().position(|note| note.contains("opening"));
    let unknown = said.iter().position(|note| note.contains("Inner01Copper"));
    let (Some(opening), Some(unknown)) = (opening, unknown) else {
        panic!("both are named: {said:?}");
    };
    assert!(opening < unknown, "openings first: {said:?}");
}

/// The same pad with openings it can build: none is listed, and nothing is
/// said about them.
#[test]
fn openings_that_build_list_none() {
    let report = report_of(&with_trapezoid(0.0));
    assert!(report.unbuildable_openings.is_empty());
    let said = incomplete(&report);
    assert!(
        !said.iter().any(|note| note.contains("opening")),
        "{said:?}"
    );
}

/// A pad that lists its solder mask opening, with a shrink it cannot take:
/// the mask and silkscreen checks read the same faces as the images, so the
/// opening is named once, as the fabrication check names it, and the run is
/// not clean.
#[test]
fn a_listed_mask_opening_that_cannot_be_built_is_named_once() {
    let mut b = with_trapezoid(-0.05);
    let pad = &mut b.footprints[0].pads[0];
    pad.layers = vec!["TopCopper".into(), "TopSolderMask".into()];
    pad.mask.paste = None;
    let report = report_of(&b);
    let kinds: Vec<MaskKind> = (report.unbuildable_openings.iter())
        .map(|o| o.kind)
        .collect();
    assert_eq!(kinds, [MaskKind::Solder]);
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    assert_eq!(report.items_not_checked(), 1);
    assert!(!report.is_clean());
}

/// A pad whose only opening is its paste (it lists `TopPaste` and no mask
/// layer): the images open no solder mask, so a solder shrink it could not
/// take is never measured, and the run stays clean.
#[test]
fn a_solder_shrink_on_a_pad_with_no_mask_opening_stays_clean() {
    let mut b = with_trapezoid(-0.05);
    let pad = &mut b.footprints[0].pads[0];
    pad.layers = vec!["TopCopper".into(), "TopPaste".into()];
    pad.mask.paste = None;
    let report = report_of(&b);
    assert!(report.unbuildable_openings.is_empty());
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    assert!(report.is_clean(), "{report:?}");
}

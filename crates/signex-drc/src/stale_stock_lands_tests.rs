//! #4244: a footprint that still has one of the eight stock lands drawn
//! mirrored before 0.0.2 gets a caution naming it, on either side and at
//! any rotation, and under a copy's name. A pad resized or turned by hand
//! is still found; a pad moved, added, removed or renumbered, the redrawn
//! 0.0.2 land and another footprint name are quiet. The caution leaves the
//! run clean and Validate passing.

use std::collections::BTreeMap;

use serde_json::Map;
use signex_i18n::{I18n, RenderTranslatable};
use signex_types::output_job::ValidateOutcome;
use signex_types::pcb::{Footprint, Pad, PcbBoard, Point};

use super::findings::{NoteLevel, check_report, run_notes_by_level};
use super::stale_stock_lands::OLD_LANDS;
use super::tests::{board, footprint, pad};
use super::*;

const RULE: i64 = 200_000;

/// A pad numbered `number` at `at` with `size`, mm, on the top copper and
/// no net.
fn land_pad(n: u128, number: &str, at: (f64, f64), size: (f64, f64)) -> Pad {
    Pad {
        number: number.to_string(),
        size: Point::new(size.0, size.1),
        net: None,
        ..pad(n, at, 0, signex_types::pcb::PadType::Smd, "TopCopper")
    }
}

/// The size every test pad has; the match does not read it.
const SIZE: (f64, f64) = (1.0, 0.6);

/// U1 named `name`, with the pads of the old land `name` at the places the
/// 0.0.1 file drew them.
fn old_footprint(name: &str) -> Footprint {
    let land = (OLD_LANDS.iter())
        .find(|land| land.name == name)
        .unwrap_or_else(|| panic!("{name} is not an old land"));
    let pads = (land.pads.iter().zip(1..))
        .map(|(old, n)| land_pad(n, old.number, old.at, SIZE))
        .collect();
    named(name, pads)
}

/// U1 named `name` with `pads`, top side, unrotated.
fn named(name: &str, pads: Vec<Pad>) -> Footprint {
    Footprint {
        footprint_id: name.to_string(),
        ..footprint(1, pads)
    }
}

fn report_of(footprints: Vec<Footprint>) -> DrcReport {
    run(&board(footprints, vec![], vec![]), &DrcRules::new(RULE))
}

/// The cautions `report`'s run says, in en-US.
fn cautions(report: &DrcReport) -> Vec<String> {
    (run_notes_by_level(report).into_iter())
        .filter(|(level, _)| *level == NoteLevel::Caution)
        .map(|(_, note)| note.render_en_us())
        .collect()
}

/// A board with `name`'s old land placed as U1 gives the one caution,
/// naming U1 and the land.
fn assert_cautioned(name: &str) {
    let report = report_of(vec![old_footprint(name)]);
    assert_eq!(report.stale_stock_lands.len(), 1, "{name}");
    assert_eq!(report.stale_stock_lands[0].land, name);
    assert_eq!(report.stale_stock_lands[0].designator, "U1");
    let said = cautions(&report);
    assert_eq!(
        said,
        [format!(
            "DRC: footprint U1 has the mirrored stock land {name}, footprint version 0.0.1: \
             the part's pins land on the wrong pads. \
             For a part from the Stock library, tick its row in Update PCB and execute. \
             A part without a library reference: replace its footprint by hand. \
             A copy in your own library is still mirrored: redraw it there, \
             then replace the footprint. \
             A routed board needs rerouting after the replacement, then a new DRC run."
        )],
        "{name}"
    );
}

#[test]
fn an_old_soic8_land_gets_a_caution_naming_it() {
    assert_cautioned("SOIC-8");
}

#[test]
fn an_old_soic14_land_gets_a_caution_naming_it() {
    assert_cautioned("SOIC-14");
}

#[test]
fn an_old_soic16_land_gets_a_caution_naming_it() {
    assert_cautioned("SOIC-16");
}

#[test]
fn an_old_qfn16_land_gets_a_caution_naming_it() {
    assert_cautioned("QFN-16");
}

#[test]
fn an_old_sot23_land_gets_a_caution_naming_it() {
    assert_cautioned("SOT-23");
}

#[test]
fn an_old_crystal_3225_land_gets_a_caution_naming_it() {
    assert_cautioned("Crystal-3225-4Pad");
}

#[test]
fn an_old_2x05_header_land_gets_a_caution_naming_it() {
    assert_cautioned("PinHeader-2x05-P2.54mm");
}

#[test]
fn an_old_2x10_header_land_gets_a_caution_naming_it() {
    assert_cautioned("PinHeader-2x10-P2.54mm");
}

#[test]
fn an_old_land_turned_90_degrees_and_moved_is_still_found() {
    let turned = Footprint {
        position: Point::new(12.5, -7.25),
        rotation: 90.0,
        ..old_footprint("SOIC-8")
    };
    let report = report_of(vec![turned]);
    assert_eq!(report.stale_stock_lands.len(), 1, "{report:?}");
}

/// The flip swaps the layers and mirrors the rotation; the pads keep their
/// place in the footprint's frame, so the old land is still the old land.
#[test]
fn an_old_land_flipped_to_the_bottom_side_is_still_found() {
    let mut bottom = Footprint {
        rotation: 30.0,
        ..old_footprint("SOT-23")
    };
    pcb_geom::flip_footprint(&mut bottom);
    assert_eq!(bottom.layer, "BottomCopper");
    let report = report_of(vec![bottom]);
    assert_eq!(report.stale_stock_lands.len(), 1, "{report:?}");
    assert_eq!(report.stale_stock_lands[0].land, "SOT-23");
}

/// A board file stores nm, so a pad off by less than half a micrometre is
/// the same pad.
#[test]
fn a_pad_off_by_under_half_a_micrometre_is_the_same_pad() {
    let mut fp = old_footprint("SOIC-8");
    fp.pads[0].position.x += 0.000_4;
    assert_eq!(report_of(vec![fp]).stale_stock_lands.len(), 1);
}

#[test]
fn an_old_land_with_one_pad_moved_by_hand_is_quiet() {
    let mut fp = old_footprint("SOIC-8");
    fp.pads[3].position.y += 0.01;
    let report = report_of(vec![fp]);
    assert!(report.stale_stock_lands.is_empty(), "{report:?}");
    assert!(cautions(&report).is_empty());
}

/// The places of the numbers make the land mirrored; turning a pad in
/// place does not change them.
#[test]
fn an_old_land_with_one_pad_turned_by_hand_is_still_found() {
    let mut fp = old_footprint("SOT-23");
    fp.pads[2].rotation = 90.0;
    let report = report_of(vec![fp]);
    assert_eq!(report.stale_stock_lands.len(), 1, "{report:?}");
    assert_eq!(report.stale_stock_lands[0].land, "SOT-23");
}

/// A SOIC-8 whose pad 1 was only made longer is still mirrored.
#[test]
fn an_old_land_with_one_pad_resized_by_hand_is_still_found() {
    let mut fp = old_footprint("SOIC-8");
    fp.pads[0].size = Point::new(2.2, 0.6);
    let report = report_of(vec![fp]);
    assert_eq!(report.stale_stock_lands.len(), 1, "{report:?}");
    assert_eq!(report.stale_stock_lands[0].land, "SOIC-8");
}

/// A copy made into a library that already held the name is `SOIC-8 (2)`,
/// `SOIC-8 (3)`, ... (`signex_library::unique_copy_name`).
#[test]
fn an_old_land_under_a_copy_name_is_found_as_the_land() {
    for name in ["SOIC-8 (2)", "SOIC-8 (3)", "SOIC-8 (12)"] {
        let fp = Footprint {
            footprint_id: name.into(),
            ..old_footprint("SOIC-8")
        };
        let report = report_of(vec![fp]);
        assert_eq!(report.stale_stock_lands.len(), 1, "{name}");
        assert_eq!(report.stale_stock_lands[0].land, "SOIC-8", "{name}");
    }
}

/// Only the suffix the copy hands out: a space, then 2 or more in plain
/// digits in brackets, at the end.
#[test]
fn an_old_land_under_another_suffix_is_quiet() {
    for name in [
        "SOIC-8 (1)",
        "SOIC-8 (0)",
        "SOIC-8 (02)",
        "SOIC-8 (x)",
        "SOIC-8 ()",
        "SOIC-8(2)",
        "SOIC-8 (2) (2)",
        "SOIC-8 (2) copy",
    ] {
        let fp = Footprint {
            footprint_id: name.into(),
            ..old_footprint("SOIC-8")
        };
        assert!(report_of(vec![fp]).stale_stock_lands.is_empty(), "{name}");
    }
}

#[test]
fn an_old_land_with_a_pad_added_or_removed_is_quiet() {
    let mut more = old_footprint("SOT-23");
    more.pads.push(land_pad(9, "4", (0.0, 0.0), (0.8, 0.9)));
    let mut fewer = old_footprint("SOT-23");
    fewer.pads.pop();
    assert!(report_of(vec![more]).stale_stock_lands.is_empty());
    assert!(report_of(vec![fewer]).stale_stock_lands.is_empty());
}

#[test]
fn an_old_land_with_two_pads_renumbered_is_quiet() {
    let mut fp = old_footprint("Crystal-3225-4Pad");
    // Pad 1 where pad 2 was, and pad 2 where pad 1 was.
    fp.pads[0].number = "2".into();
    fp.pads[1].number = "1".into();
    assert!(report_of(vec![fp]).stale_stock_lands.is_empty());
}

/// SOIC-8 as the 0.0.2 file draws it (`assets/stock-library/footprints/
/// 019df45d-af5f-7bb0-914a-26b538180e51.snxfpt`).
#[test]
fn the_redrawn_0_0_2_soic8_land_is_quiet() {
    let rows = [
        ("1", -2.7, -1.905),
        ("2", -2.7, -0.635),
        ("3", -2.7, 0.635),
        ("4", -2.7, 1.905),
        ("5", 2.7, 1.905),
        ("6", 2.7, 0.635),
        ("7", 2.7, -0.635),
        ("8", 2.7, -1.905),
    ];
    let pads = (rows.iter().zip(1..))
        .map(|((number, x, y), n)| land_pad(n, number, (*x, *y), (1.55, 0.6)))
        .collect();
    let report = report_of(vec![named("SOIC-8", pads)]);
    assert!(report.stale_stock_lands.is_empty(), "{report:?}");
}

#[test]
fn the_old_pads_under_another_footprint_name_are_quiet() {
    let fp = Footprint {
        footprint_id: "MY-SOIC-8".into(),
        ..old_footprint("SOIC-8")
    };
    assert!(report_of(vec![fp]).stale_stock_lands.is_empty());
}

#[test]
fn a_footprint_with_no_designator_is_named_by_its_id() {
    let fp = Footprint {
        reference: String::new(),
        ..old_footprint("SOT-23")
    };
    let id = fp.uuid.to_string();
    let report = report_of(vec![fp]);
    assert_eq!(report.stale_stock_lands[0].designator, id);
}

/// A caution: the run stays clean, Validate lists it as a warning and
/// passes, and it is no coverage gap.
#[test]
fn an_old_land_caution_leaves_the_run_clean_and_validate_passing() {
    let b: PcbBoard = board(vec![old_footprint("SOIC-8")], vec![], vec![]);
    let report = run(&b, &DrcRules::new(RULE));
    assert_eq!(report.stale_stock_lands.len(), 1);
    assert!(report.is_clean(), "{report:?}");
    // No item left unchecked: the unconverted items and the footprint
    // copper drawings left out.
    assert_eq!(report.skipped.len() + report.skipped_drawings.len(), 0);
    let check = check_report(
        &report,
        &b,
        &BTreeMap::new(),
        "/p/board.snxpcb",
        Vec::new(),
        Map::new(),
        &*I18n::en_us(),
    );
    let said = cautions(&report);
    assert_eq!(check.warnings, said);
    assert_eq!(check.cautions, said);
    assert!(!check.incomplete, "{check:?}");
    // No warning that says the run skipped a part.
    assert!(check.skipped_warnings().is_empty(), "{check:?}");
    let mut outcome = ValidateOutcome::default();
    outcome.add("drc", "DRC", check);
    outcome.finish();
    assert!(outcome.failing.is_empty(), "{outcome:?}");
    assert_eq!((outcome.errors, outcome.warnings), (0, 1), "{outcome:?}");
}

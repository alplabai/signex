//! #4288: a pad whose shape cannot be built (a custom pad with no outline,
//! made in memory) has no copper to check, so the run names the pad with
//! its fault and is not clean. Before, the run listed it only as an item
//! that did not convert; now it is named once, by its fault, in place of
//! that.

use std::collections::BTreeMap;

use serde_json::Map;
use signex_i18n::{I18n, RenderTranslatable};
use signex_types::output_job::ValidateOutcome;
use signex_types::pcb::{Pad, PadShape, PadType, PcbBoard};
use signex_types::pcb_pad_shape::PadShapeFault;

use super::findings::{NoteLevel, check_report, run_notes_by_level};
use super::tests::{board, footprint, id, pad};
use super::*;

/// U1 with pad 1 a rectangle and pad 2 a custom pad with no outline.
fn with_outline_less_pad() -> PcbBoard {
    let custom = Pad {
        shape: PadShape::Custom,
        ..pad(2, (3.0, 0.0), 1, PadType::Smd, "TopCopper")
    };
    let rect = pad(1, (0.0, 0.0), 1, PadType::Smd, "TopCopper");
    board(vec![footprint(1, vec![rect, custom])], vec![], vec![])
}

fn report_of(b: &PcbBoard) -> DrcReport {
    run(b, &DrcRules::new(200_000))
}

fn u1_pad_2() -> UnbuildablePad {
    UnbuildablePad {
        pad: id(2),
        designator: Some("U1".into()),
        number: "2".into(),
        fault: PadShapeFault::OutlineTooFewCorners,
    }
}

/// The run's incomplete notes, in en-US.
fn incomplete(report: &DrcReport) -> Vec<String> {
    (run_notes_by_level(report).into_iter())
        .filter(|(level, _)| *level == NoteLevel::Incomplete)
        .map(|(_, note)| note.render_en_us())
        .collect()
}

#[test]
fn a_custom_pad_without_an_outline_leaves_the_run_not_clean_and_names_it() {
    let report = report_of(&with_outline_less_pad());
    assert_eq!(report.unbuildable_pads, [u1_pad_2()]);
    assert!(!report.is_clean());
    // Once: not also as an item that did not convert (#4288 review).
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    assert_eq!(report.items_not_checked(), 1);
    let said = incomplete(&report);
    assert_eq!(said.len(), 1, "{said:?}");
    let named: Vec<&String> = (said.iter())
        .filter(|note| note.contains("U1") && note.contains("shape cannot be built"))
        .collect();
    assert_eq!(named.len(), 1, "{said:?}");
    assert!(named[0].contains("at least 3 corners"), "{said:?}");
}

#[test]
fn a_free_pad_without_an_outline_is_named_by_its_id() {
    let mut b = board(vec![], vec![], vec![]);
    b.free.pads.push(Pad {
        shape: PadShape::Custom,
        ..pad(7, (0.0, 0.0), 1, PadType::Smd, "TopCopper")
    });
    let report = report_of(&b);
    let want = UnbuildablePad {
        pad: id(7),
        designator: None,
        number: "7".into(),
        fault: PadShapeFault::OutlineTooFewCorners,
    };
    assert_eq!(report.unbuildable_pads, [want]);
    assert!(!report.is_clean());
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    assert_eq!(report.items_not_checked(), 1);
    let said = incomplete(&report);
    let free = id(7).to_string();
    let named = |note: &&String| note.contains("free pad") && note.contains(&free);
    assert!(said.iter().any(|note| named(&note)), "{said:?}");
}

/// Validate (and `check_drc`, `signex-batch`): the pad is an incomplete
/// note, so the DRC fails Validate as a check that did not cover the board.
#[test]
fn validate_fails_a_run_with_a_pad_that_cannot_be_built() {
    let b = with_outline_less_pad();
    let check = check_report(
        &report_of(&b),
        &b,
        &BTreeMap::new(),
        "/p/board.snxpcb",
        Vec::new(),
        Map::new(),
        &*I18n::en_us(),
    );
    let gap = (check.gaps.iter()).find(|gap| gap.code == "drc-note-pad-unbuildable");
    assert!(gap.is_some(), "{:?}", check.gaps);
    let mut outcome = ValidateOutcome::default();
    outcome.add("drc", "DRC", check);
    outcome.finish();
    assert_eq!(outcome.failing, vec!["drc"], "{outcome:?}");
}

/// A board whose pads all build lists none.
#[test]
fn a_board_whose_pads_all_build_lists_none() {
    let rect = pad(1, (0.0, 0.0), 1, PadType::Smd, "TopCopper");
    let report = report_of(&board(vec![footprint(1, vec![rect])], vec![], vec![]));
    assert!(report.unbuildable_pads.is_empty());
}

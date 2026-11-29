//! #3240 (mockup row 162): a row whose kind cannot be taken into the
//! schematic yet has no Update schematic choice, rather than a dead greyed
//! one; a value row keeps it. The Action captions still start at one x.

use signex_engine::pcb::eco::{
    BackChange, BackGroup, BackKey, BackRow, EcoChange, EcoGroup, EcoKey, EcoRow,
};
use signex_types::schematic::InstancePath;
use uuid::Uuid;

use super::link_row_tests::{app_with, laid_out, link_j1};
use crate::layout_probe::{LaidOutText, find};

const R4: Uuid = Uuid::from_u128(0xa5);

/// R4 is 10k on the sheet and 12k on the board, both ways listed.
fn value_r4() -> (EcoRow, BackRow) {
    let eco = EcoRow {
        key: EcoKey::SetValue(R4),
        group: EcoGroup::Values,
        change: EcoChange::SetValue {
            footprint: R4,
            reference: "R4".into(),
            from: "12k".into(),
            to: "10k".into(),
        },
        default_on: true,
        on: true,
        blocked: None,
        needs: Vec::new(),
    };
    let back = BackRow {
        key: BackKey::Value(R4),
        group: BackGroup::Values,
        change: BackChange::Value {
            footprint: R4,
            sheet: InstancePath::root(),
            units: vec![Uuid::from_u128(0x104)],
            reference: "R4".into(),
            from: "10k".into(),
            to: "12k".into(),
        },
        on: true,
        blocked: None,
    };
    (eco, back)
}

/// The direction labels drawn in the table rows, below the headings (the
/// "Set shown rows" choice above them is not counted).
fn row_labels(laid: &[LaidOutText], label: &str) -> usize {
    let headings = find(laid, "Object").bounds.y;
    laid.iter()
        .filter(|t| t.text == label && t.bounds.y > headings + 1.0)
        .count()
}

#[test]
fn a_missing_on_board_row_has_no_update_schematic_choice() {
    let app = app_with(vec![link_j1()], Vec::new());
    let laid = laid_out(&app);
    assert_eq!(row_labels(&laid, "Update PCB"), 1, "the row is drawn");
    assert_eq!(row_labels(&laid, "Skip"), 1);
    assert_eq!(row_labels(&laid, "Update schematic"), 0, "no dead choice");
}

#[test]
fn a_value_row_keeps_its_update_schematic_choice() {
    let (eco, back) = value_r4();
    let app = app_with(vec![link_j1(), eco], vec![back]);
    let laid = laid_out(&app);
    assert_eq!(row_labels(&laid, "Update PCB"), 2, "both rows drawn");
    assert_eq!(row_labels(&laid, "Update schematic"), 1, "the value row");
}

/// Mockup row 162 draws one control width: the caption of a row with two
/// choices starts where the caption of a row with three does.
#[test]
fn the_action_captions_line_up_with_or_without_update_schematic() {
    let (eco, back) = value_r4();
    let app = app_with(vec![link_j1(), eco], vec![back]);
    let laid = laid_out(&app);
    let two = find(&laid, "Link to its part").bounds;
    let three = find(&laid, "Set value").bounds;
    assert!(
        (two.x - three.x).abs() < 1.0,
        "the link row's caption at {two:?}, the value row's at {three:?}"
    );
}

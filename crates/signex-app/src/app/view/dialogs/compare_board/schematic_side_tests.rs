//! #3240 (mockup row 162): a row whose kind cannot be taken into the
//! schematic yet has no Update schematic choice, rather than a dead greyed
//! one; a value row keeps it. The Action captions still start at one x.
//! #2691: a row a take is paired with offers it too.

use signex_engine::pcb::eco::{
    BackChange, BackGroup, BackKey, BackRow, Direction, EcoChange, EcoGroup, EcoKey, EcoRow,
    TakeChange, TakeKey, TakeList, TakeRow,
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

/// Retargeted for #2691 (Caner, 2026-11-29): the row is a link row, which
/// no take pairs with, and the report has its takes attached as the dialog
/// always has them, so it still offers no dead Update schematic choice.
#[test]
fn a_link_row_has_no_update_schematic_choice_with_the_takes_attached() {
    let mut app = app_with(vec![link_j1()], Vec::new());
    let state = app.ui_state.compare_board.as_mut().unwrap();
    let report = state.report.as_mut().unwrap();
    report.attach_takes(TakeList { rows: Vec::new() });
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

/// #2691: an Extra on board row with its take offers Update schematic, and
/// choosing it names what it does.
#[test]
fn an_extra_on_board_row_with_a_take_offers_add_to_schematic() {
    const TP3: Uuid = Uuid::from_u128(0xa4);
    let remove = EcoRow {
        key: EcoKey::RemoveFootprint(TP3),
        group: EcoGroup::RemoveFootprints,
        change: EcoChange::RemoveFootprint {
            footprint: TP3,
            reference: "TP3".into(),
        },
        default_on: true,
        on: true,
        blocked: None,
        needs: Vec::new(),
    };
    let mut app = app_with(vec![remove], Vec::new());
    let take = TakeRow {
        key: TakeKey::AddPart(TP3),
        change: TakeChange::AddPart {
            footprint: TP3,
            sheet: InstancePath::root(),
            unit: signex_engine::pcb::eco::board_part_unit(TP3),
            relink: true,
            reference: "TP3".into(),
            value: "TestPoint".into(),
            binding: "TP_1mm".into(),
            footprint_id: "TP_1mm".into(),
            footprint_name: "TP_1mm".into(),
            pads: vec!["1".into()],
        },
        blocked: None,
    };
    let state = app.ui_state.compare_board.as_mut().unwrap();
    let report = state.report.as_mut().unwrap();
    report.attach_takes(TakeList { rows: vec![take] });
    let id = report.rows[0].id();
    report.set_direction(&id, Direction::UpdateSchematic);
    let laid = laid_out(&app);
    assert_eq!(row_labels(&laid, "Update schematic"), 1, "offered");
    find(&laid, "Add to schematic");
}

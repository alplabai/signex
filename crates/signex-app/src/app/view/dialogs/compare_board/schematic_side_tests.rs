//! #3240 (mockup row 162): a row whose kind cannot be taken into the
//! schematic yet has no Update schematic choice, rather than a dead greyed
//! one; a value row keeps it.

use std::path::PathBuf;

use iced::Size;
use signex_engine::pcb::eco::{
    BackChange, BackChangeList, BackGroup, BackKey, BackRow, EcoChange, EcoChangeList, EcoGroup,
    EcoKey, EcoRow, compare,
};
use signex_types::pcb::SymbolLink;
use signex_types::schematic::InstancePath;
use uuid::Uuid;

use crate::app::Signex;
use crate::app::compare_board::CompareBoardState;
use crate::app::update_pcb::Phase;
use crate::layout_probe::{LaidOutText, find, lay_out_texts};

const R4: Uuid = Uuid::from_u128(0xa5);

fn eco_row(key: EcoKey, group: EcoGroup, change: EcoChange) -> EcoRow {
    EcoRow {
        key,
        group,
        change,
        default_on: true,
        on: true,
        blocked: None,
        needs: Vec::new(),
    }
}

/// J1 is on the board, unlinked: a Missing on board row.
fn link_j1() -> EcoRow {
    let footprint = Uuid::from_u128(0xa6);
    eco_row(
        EcoKey::Link(footprint),
        EcoGroup::Links,
        EcoChange::Link {
            footprint,
            reference: "J1".into(),
            link: SymbolLink::new(InstancePath::root(), [Uuid::from_u128(0x103)]),
        },
    )
}

/// R4 is 10k on the sheet and 12k on the board, both ways listed.
fn value_r4() -> (EcoRow, BackRow) {
    let eco = eco_row(
        EcoKey::SetValue(R4),
        EcoGroup::Values,
        EcoChange::SetValue {
            footprint: R4,
            reference: "R4".into(),
            from: "12k".into(),
            to: "10k".into(),
        },
    );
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

/// The dialog open, ready, on a report of the rows given.
fn app_with(eco_rows: Vec<EcoRow>, back_rows: Vec<BackRow>) -> Signex {
    let (mut app, _t) = Signex::new();
    app.ui_state.window_size = (1440.0, 900.0);
    let project = app.document_state.mint_project_id();
    let mut state = CompareBoardState::new(
        project,
        "p.snxsch".to_string(),
        PathBuf::from("/w/p.snxpcb"),
    );
    let eco = EcoChangeList {
        revision: 1,
        rows: eco_rows,
        notes: Vec::new(),
        pad_locks: Vec::new(),
    };
    let back = BackChangeList {
        revision: 1,
        rows: back_rows,
        ..BackChangeList::default()
    };
    state.report = Some(compare(&eco, &back));
    state.phase = Phase::Ready;
    app.ui_state.compare_board = Some(Box::new(state));
    app
}

fn laid_out(app: &Signex) -> Vec<LaidOutText> {
    lay_out_texts(app.view_compare_board_card(), Size::new(1440.0, 900.0))
        .into_iter()
        .map(|mut t| {
            t.text = t.text.replace(['\u{2068}', '\u{2069}'], "");
            t
        })
        .collect()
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

//! The sheets of a board footprint swap: a board that refuses its step puts
//! every linked sheet back, and a sheet that refuses its own is left out
//! while the others and the board go on.

use std::path::{Path, PathBuf};

use signex_engine::Command;
use signex_types::part::FootprintSourceRef;
use signex_types::pcb::{Footprint, SymbolLink};
use signex_types::schematic::InstancePath;
use uuid::Uuid;

use super::SwapRefusal;
use super::part_swap_tests::{FP, UNIT_A, app_with, board, sheet};
use crate::app::core::undo_groups::BOARDS_TURN;
use crate::app::document_lease::tests::{hold, holder_host};
use crate::app::handlers::menu::export::tests::open_with;
use crate::app::{Signex, UndoGroupKind};
use crate::diagnostics::Capture;

/// A second component, U2, linked to one unit on a sheet of its own.
const FP_2: Uuid = Uuid::from_u128(0xf2);
const UNIT_2: Uuid = Uuid::from_u128(0xc);
const WHAT: &str = "Change Footprint";

/// The board with U1 and U2, and their two sheets, loaded with no tab.
struct Rig {
    app: Signex,
    board: PathBuf,
    first: PathBuf,
    second: PathBuf,
    _dir: tempfile::TempDir,
}

fn rig() -> Rig {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().unwrap();
    let mut both = board();
    let mut other = both.footprints[0].clone();
    other.uuid = FP_2;
    other.reference = "U2".into();
    other.position.y = 40.0;
    for (n, pad) in (0x21u128..).zip(&mut other.pads) {
        pad.uuid = Uuid::from_u128(n);
    }
    let root = InstancePath::from_chain(Vec::new());
    other.schematic_link = Some(SymbolLink::new(root, [UNIT_2]));
    both.footprints.push(other);
    let (mut app, board, first) = app_with(dir.path(), both);
    let second = dir.path().join("second.snxsch");
    let mut part = sheet();
    part.symbols.truncate(1);
    part.symbols[0].uuid = UNIT_2;
    part.symbols[0].reference = "U2".into();
    open_with(&mut app.document_state, &second, part);
    Rig {
        app,
        board,
        first,
        second,
        _dir: dir,
    }
}

/// The footprint both components are swapped to.
fn template() -> Footprint {
    let mut template = board().footprints.remove(0);
    template.uuid = Uuid::from_u128(0xe0);
    template.footprint_id = "NEW8".into();
    template.schematic_link = None;
    template.library_ref = Some(FootprintSourceRef {
        library: Uuid::from_u128(0xe1),
        footprint: Uuid::from_u128(0xe2),
        version: "1".into(),
    });
    template
}

/// The footprint of the part `unit` on the sheet at `path`.
fn part_footprint(app: &Signex, path: &Path, unit: Uuid) -> String {
    let symbols = &app.document_state.engines[path].document().symbols;
    let part = symbols.iter().find(|s| s.uuid == unit).expect("the part");
    part.footprint.clone()
}

fn board_footprints(app: &Signex, board: &Path) -> Vec<String> {
    let board = app.document_state.pcb_board(board).expect("the board");
    let ids = board.footprints.iter().map(|fp| fp.footprint_id.clone());
    ids.collect()
}

#[test]
fn a_board_that_refuses_puts_every_linked_sheet_back() {
    let (host, book) = holder_host();
    let mut rig = rig();
    rig.app = rig.app.with_extensions(host);
    let sheets = [(&rig.first, UNIT_A), (&rig.second, UNIT_2)];
    let revision = |app: &Signex, path: &Path| app.document_state.engines[path].revision();
    let before = sheets.map(|(path, _)| revision(&rig.app, path));
    hold(&book, &rig.board);

    let swapped = (rig.app).run_footprint_swap(&rig.board, &[FP, FP_2], &template(), WHAT, false);

    assert!(
        matches!(swapped, Err(SwapRefusal::NotRun(_))),
        "{swapped:?}"
    );
    assert_eq!(board_footprints(&rig.app, &rig.board), ["SO8", "SO8"]);
    for ((path, unit), before) in sheets.into_iter().zip(before) {
        assert_eq!(part_footprint(&rig.app, path, unit), "", "put back");
        assert_ne!(revision(&rig.app, path), before, "it was changed first");
        let engine = &rig.app.document_state.engines[path];
        assert!(!engine.can_undo() && !engine.can_redo(), "no step is left");
        assert!(!rig.app.document_state.is_document_dirty(path));
    }
    assert!(rig.app.document_state.undo_groups.is_empty());
}

#[test]
fn a_sheet_that_refuses_is_named_and_the_others_change_with_the_board() {
    let mut rig = rig();
    let engine = (rig.app.document_state.engines.get_mut(&rig.second)).expect("second");
    let lock = Command::SetSymbolLocked {
        symbol_id: UNIT_2,
        locked: true,
    };
    engine.execute(lock).expect("lock U2");
    let said = Capture::begin();

    let swapped = (rig.app).run_footprint_swap(&rig.board, &[FP, FP_2], &template(), WHAT, false);

    assert!(matches!(swapped, Ok(Some(_))), "{swapped:?}");
    let lines = said.finish();
    let refused = |line: &str| {
        line.starts_with("Change Footprint: '") && line.contains("second.snxsch' was not updated")
    };
    assert!(lines.iter().any(|line| refused(&line.message)), "{lines:?}");
    assert_eq!(board_footprints(&rig.app, &rig.board), ["NEW8", "NEW8"]);
    assert_ne!(part_footprint(&rig.app, &rig.first, UNIT_A), "");
    assert_eq!(part_footprint(&rig.app, &rig.second, UNIT_2), "");
    let recorded: Vec<_> = rig.app.document_state.undo_groups.values().collect();
    let [group] = recorded[..] else {
        panic!("one group: {recorded:?}");
    };
    assert_eq!(group.kind, UndoGroupKind::FootprintSwap);
    assert_eq!(group.live, [rig.first.clone()]);
    assert_eq!(group.others.at(BOARDS_TURN), [rig.board.clone()]);
    assert!(group.parked.is_empty() && group.clean_before.is_empty());

    assert!(rig.app.step_board_history(&rig.board, true));
    assert_eq!(board_footprints(&rig.app, &rig.board), ["SO8", "SO8"]);
    assert_eq!(part_footprint(&rig.app, &rig.first, UNIT_A), "");
}

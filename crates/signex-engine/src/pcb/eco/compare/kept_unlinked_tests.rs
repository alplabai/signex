//! #3394 — a footprint Update PCB keeps unlinked (placed on the board
//! without a part, #2505) is an Extra on board row: skipped by default, its
//! Update PCB removal blocked with the reason, its Update schematic the Add
//! to schematic take, and the choice kept over a refresh.

use super::super::fixture::*;
use super::*;
use crate::pcb::eco::{EcoChange, TakeChange, TakeKey, TakeList, TakeRow};

const TP1: u128 = 0xa5;

fn kept_tp1() -> EcoNote {
    EcoNote::KeptUnlinked {
        footprint: u(TP1),
        reference: "TP1".into(),
    }
}

fn eco_with_kept() -> EcoChangeList {
    EcoChangeList {
        revision: 3,
        rows: Vec::new(),
        notes: vec![kept_tp1()],
        pad_locks: Vec::new(),
    }
}

fn add_tp1() -> TakeRow {
    TakeRow {
        key: TakeKey::AddPart(u(TP1)),
        change: TakeChange::AddPart {
            footprint: u(TP1),
            sheet: root(),
            unit: crate::pcb::eco::board_part_unit(u(TP1)),
            relink: true,
            reference: "TP1".into(),
            value: "TestPoint".into(),
            binding: "R0603".into(),
            footprint_id: "R0603".into(),
            footprint_name: "R0603".into(),
            pads: vec!["1".into(), "2".into()],
        },
        blocked: None,
    }
}

fn kept_key() -> EcoKey {
    EcoKey::RemoveFootprint(u(TP1))
}

fn kept_row(report: &CompareReport) -> &CompareRow {
    report
        .rows
        .iter()
        .find(|r| r.pcb.as_ref() == Some(&kept_key()))
        .expect("TP1 has a row")
}

#[test]
fn a_footprint_kept_unlinked_is_an_extra_on_board_row_whose_removal_is_blocked() {
    let report = compare(&eco_with_kept(), &BackChangeList::default());
    assert!(!report.in_sync(), "TP1 is a difference");
    let row = kept_row(&report);
    assert_eq!(row.kind, CompareKind::ExtraOnBoard);
    assert_eq!(row.object, CompareObject::Designator("TP1".into()));
    assert_eq!(row.schematic, None, "not in the schematic");
    assert_eq!(row.board, Some(CompareValue::Text("TP1".into())));
    assert_eq!(row.jump.footprint, Some(u(TP1)));
    assert_eq!(row.direction, Direction::Skip, "Skip by default");
    assert_eq!(
        row.unavailable(Direction::UpdatePcb),
        Some(Unavailable::Board(EcoBlock::PlacedWithoutPart)),
        "Update PCB keeps it, so its removal is refused with the reason"
    );
    assert!(row.offers(Direction::UpdatePcb), "shown greyed, not hidden");
    assert_eq!(
        row.action(Direction::UpdatePcb),
        Some(CompareAction::RemoveFromBoard)
    );
    assert!(
        !row.offers(Direction::UpdateSchematic),
        "no take read: no Update schematic"
    );
    assert_eq!(report.kind_count(Some(CompareKind::ExtraOnBoard)), 1);
    // The note stays, and the Update PCB list gains no removal row.
    assert_eq!(report.eco_notes(), [kept_tp1()]);
    assert!(report.eco().row(&kept_key()).is_none());
    assert!(report.eco().rows.is_empty());
}

#[test]
fn its_update_schematic_adds_the_part_and_update_pcb_is_never_chosen() {
    let mut report = compare(&eco_with_kept(), &BackChangeList::default());
    report.attach_takes(TakeList {
        rows: vec![add_tp1()],
    });
    let row = kept_row(&report).clone();
    assert!(row.offers(Direction::UpdateSchematic));
    assert!(row.allows(Direction::UpdateSchematic));
    assert_eq!(
        row.action(Direction::UpdateSchematic),
        Some(CompareAction::AddToSchematic)
    );
    assert_eq!(row.direction, Direction::Skip, "a take is never a default");

    assert!(!report.set_direction(&row.id(), Direction::UpdatePcb));
    assert_eq!(kept_row(&report).direction, Direction::Skip);
    report.set_shown(Some(CompareKind::ExtraOnBoard), Direction::UpdatePcb);
    assert_eq!(kept_row(&report).direction, Direction::Skip);
    assert!(report.board_deletions().is_empty());

    report.set_direction(&row.id(), Direction::UpdateSchematic);
    assert_eq!(report.chosen_takes(), vec![add_tp1()]);
    assert_eq!(report.counts().to_schematic, 1);
    // #3509: the board only gains TP1's link to its new part, so the next
    // Compare finds the pair; nothing is removed or changed there.
    let (eco, _) = report.ticks();
    let link = EcoKey::Link(u(TP1));
    assert_eq!(eco.rows.len(), 1, "{:?}", eco.rows);
    let row = eco.row(&link).expect("the link row");
    assert!(eco.applies(row));
    assert!(matches!(
        &row.change,
        EcoChange::Link { link, .. }
            if link.names_part(&root(), &[crate::pcb::eco::board_part_unit(u(TP1))])
    ));
}

#[test]
fn a_command_line_update_pcb_on_it_is_refused_with_the_reason() {
    let mut report = compare(&eco_with_kept(), &BackChangeList::default());
    let token = kept_row(&report).token();
    let refusal = report
        .choose(&[(token.clone(), Direction::UpdatePcb)])
        .expect_err("refused");
    assert_eq!(
        refusal,
        ChooseRefusal::NotAllowed {
            row: token,
            direction: Direction::UpdatePcb,
            why: Unavailable::Board(EcoBlock::PlacedWithoutPart),
        }
    );
    let text = report.report_text();
    assert!(
        text.contains("\nExtra on board\n  TP1: schematic (not in schematic), board TP1 -> Skip\n"),
        "{text}"
    );
    assert!(
        text.contains(
            "    Update PCB blocked: placed on the board without a part; Update PCB keeps it\n"
        ),
        "{text}"
    );
}

/// Its Update PCB is always blocked, so the command line's answer does not
/// say it removes from the board.
#[test]
fn its_answer_does_not_say_it_removes_from_the_board() {
    let report = compare(&eco_with_kept(), &BackChangeList::default());
    assert!(!kept_row(&report).removes_from_board);
    let answer = report.answer();
    let extra = answer["differences"]
        .as_array()
        .expect("the differences")
        .iter()
        .find(|row| row["kind"] == "extra_on_board")
        .expect("the TP1 row");
    assert_eq!(extra["removes_from_board"], false);
}

#[test]
fn a_design_read_lists_it_and_a_refresh_keeps_its_choice() {
    let parts = vec![part("R1", &[0x101], "10k", Ok(r0603()))];
    let board = board(vec![
        board_fp(0xa1, "R1", "22k", &[0x101], &r0603(), (10.0, 10.0)),
        board_fp(TP1, "TP1", "TestPoint", &[], &r0603(), (20.0, 10.0)),
    ]);
    let design = Design::new(board, parts, netlist(&[]));
    let mut report = compare(&design.diff(), &BackChangeList::default());
    report.attach_takes(TakeList {
        rows: vec![add_tp1()],
    });
    report.refresh_nets(&design.input());
    let row = kept_row(&report).clone();
    assert_eq!(
        row.board,
        Some(CompareValue::Part {
            value: "TestPoint".into(),
            footprint: "R0603".into(),
        }),
        "the board side is described from the board"
    );
    report.set_direction(&row.id(), Direction::UpdateSchematic);
    report.refresh_nets(&design.input());
    assert_eq!(
        kept_row(&report).direction,
        Direction::UpdateSchematic,
        "kept over a net refresh"
    );
    let mut again = compare(&design.diff(), &BackChangeList::default());
    again.attach_takes(TakeList {
        rows: vec![add_tp1()],
    });
    again.keep_choices_from(&report);
    assert_eq!(kept_row(&again).direction, Direction::UpdateSchematic);
}

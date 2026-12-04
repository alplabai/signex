//! The rows of a report: one per Update PCB row, one per footprint Update
//! PCB keeps unlinked, its Back Annotate pair joined to it, then the Back
//! Annotate rows nothing pairs with, each with its default direction.

use std::collections::HashSet;

use signex_net::cross_probe::PartOccurrence;
use signex_types::pcb::PadNet;
use uuid::Uuid;

use super::{
    CompareAction, CompareJump, CompareKind, CompareObject, CompareReport, CompareRow,
    CompareValue, Compared, Direction,
};
use crate::pcb::eco::back::{BackBlock, BackChange, BackChangeList, BackKey, BackRow};
use crate::pcb::eco::change::{EcoBlock, EcoChange, EcoChangeList, EcoKey, EcoNote, EcoRow};
use crate::pcb::eco::take::{TakeChange, TakeKey, TakeList};

/// The report of `eco` and `back`, read from the same board and design,
/// with the default directions.
pub fn compare(eco: &EcoChangeList, back: &BackChangeList) -> CompareReport {
    let needed = needed_keys(eco);
    let mut rows: Vec<(CompareRow, bool)> = eco
        .rows
        .iter()
        .filter(|row| !only_locks_pad(row, &needed) && !reads_same(row, &needed))
        .filter_map(eco_row)
        .collect();
    rows.extend(eco.notes.iter().filter_map(|note| match note {
        EcoNote::KeptUnlinked {
            footprint,
            reference,
        } => Some((kept_unlinked_row(*footprint, reference), false)),
        _ => None,
    }));
    for back_row in &back.rows {
        let paired = rows
            .iter_mut()
            .find(|(row, _)| pairs_with(row, back_row.key));
        match paired {
            Some((row, _)) => pair(row, &back_row.change, back_row.key, &back_row.blocked),
            None => rows.push((back_only_row(back_row), true)),
        }
    }
    rows.sort_by_key(|(row, _)| row.kind);
    // Apply sets no lock the report does not show (docs/UPDATE_PCB.md).
    let eco = EcoChangeList {
        pad_locks: Vec::new(),
        ..eco.clone()
    };
    let mut report = CompareReport {
        rows: Vec::with_capacity(rows.len()),
        compared: Compared::default(),
        eco,
        back: back.clone(),
        takes: TakeList::default(),
    };
    for (mut row, starts_on) in rows {
        row.direction = default_direction(&row, starts_on);
        report.rows.push(row);
    }
    report.sync_ticks();
    report
}

/// Guards hand-built lists only: `pad_rows` no longer emits from == to rows (#3060).
fn only_locks_pad(row: &EcoRow, needed: &HashSet<EcoKey>) -> bool {
    matches!(&row.change, EcoChange::PadNet { from, to, .. } if from == to)
        && !needed.contains(&row.key)
}

/// Every key some row needs, built once per call so each row's check is a
/// lookup, not a scan of the list.
fn needed_keys(eco: &EcoChangeList) -> HashSet<EcoKey> {
    eco.rows
        .iter()
        .flat_map(|row| row.needs.iter().cloned())
        .collect()
}

/// A pad row whose two sides read the same net name (U1 pin 3 +5V / +5V)
/// tied to other rows: not drawn (mockup row 162), its tick follows those
/// rows ([`tick_folded`]). One tied to nothing stays drawn, as no other row
/// would carry its change. A blocked one stays drawn too: its reason is the
/// only place the user sees why a row that needs it waits.
fn reads_same(row: &EcoRow, needed: &HashSet<EcoKey>) -> bool {
    matches!(&row.change, EcoChange::PadNet { from, to, .. } if net_name(from) == net_name(to))
        && row.blocked.is_none()
        && (needed.contains(&row.key) || !row.needs.is_empty())
}

/// Tick each pad row [`reads_same`] keeps out of the report as the rows
/// around it say: on while a ticked row needs it, or while every row it
/// needs is ticked; off otherwise.
pub(super) fn tick_folded(eco: &mut EcoChangeList) {
    let needed = needed_keys(eco);
    let folded: Vec<usize> = (0..eco.rows.len())
        .filter(|&i| !only_locks_pad(&eco.rows[i], &needed) && reads_same(&eco.rows[i], &needed))
        .collect();
    // Folded rows are never blocked (`reads_same`), so `on` is set directly.
    for &i in &folded {
        eco.rows[i].on = false;
    }
    let ticked = eco.rows.iter().filter(|row| row.on);
    let mut on: HashSet<EcoKey> = ticked.clone().map(|row| row.key.clone()).collect();
    let mut needed_by_on: HashSet<EcoKey> =
        ticked.flat_map(|row| row.needs.iter().cloned()).collect();
    // A pass that changes anything ticks one more folded row, so this ends
    // within `folded.len()` passes.
    let mut changed = true;
    while changed {
        changed = false;
        for &i in &folded {
            let row = &eco.rows[i];
            if !follows(row, &on, &needed_by_on) {
                continue;
            }
            on.insert(row.key.clone());
            needed_by_on.extend(row.needs.iter().cloned());
            eco.rows[i].on = true;
            changed = true;
        }
    }
}

/// An unticked folded row that a ticked row needs, or whose every need is
/// ticked.
fn follows(row: &EcoRow, on: &HashSet<EcoKey>, needed_by_on: &HashSet<EcoKey>) -> bool {
    let needs_met = !row.needs.is_empty() && row.needs.iter().all(|key| on.contains(key));
    !row.on && (needed_by_on.contains(&row.key) || needs_met)
}

/// Destructive and board-originated rows, and rows Update PCB starts
/// unticked, are skipped; the schematic wins where it can, else the board.
fn default_direction(row: &CompareRow, pcb_starts_on: bool) -> Direction {
    let skipped_kind = matches!(
        row.kind,
        CompareKind::ExtraOnBoard | CompareKind::FootprintMismatch
    );
    if skipped_kind || (row.pcb.is_some() && !pcb_starts_on) {
        return Direction::Skip;
    }
    [Direction::UpdatePcb, Direction::UpdateSchematic]
        .into_iter()
        .find(|d| row.allows(*d))
        .unwrap_or(Direction::Skip)
}

/// The Back Annotate row keyed `key` changes the same field of the same
/// footprint as `row`'s Update PCB row.
fn pairs_with(row: &CompareRow, key: BackKey) -> bool {
    if row.back.is_some() {
        return false;
    }
    matches!(
        (&row.pcb, key),
        (Some(EcoKey::SetDesignator(a)), BackKey::Designator(b))
            | (Some(EcoKey::SetValue(a)), BackKey::Value(b))
            | (Some(EcoKey::ChangeFootprint(a)), BackKey::Footprint(b))
            if *a == b
    )
}

fn text(s: &str) -> Option<CompareValue> {
    Some(CompareValue::Text(s.to_string()))
}

fn net_value(net: &Option<PadNet>) -> Option<CompareValue> {
    Some(
        net.as_ref()
            .map_or(CompareValue::NoNet, |n| CompareValue::Text(n.name.clone())),
    )
}

fn net_name(net: &Option<PadNet>) -> Option<String> {
    net.as_ref().map(|n| n.name.clone())
}

fn designator(s: &str) -> CompareObject {
    CompareObject::Designator(s.trim().to_string())
}

/// The Extra on board row of a footprint Update PCB keeps unlinked (#3394):
/// keyed as its removal would be, so its take (Add to schematic) pairs with
/// it, but that removal is blocked, as Update PCB keeps the footprint on
/// purpose (#2505), so it never removes from the board. It starts skipped,
/// as every Extra on board row does.
fn kept_unlinked_row(footprint: Uuid, reference: &str) -> CompareRow {
    CompareRow {
        kind: CompareKind::ExtraOnBoard,
        object: designator(reference),
        schematic: None,
        board: text(reference.trim()),
        pcb: Some(EcoKey::RemoveFootprint(footprint)),
        back: None,
        pcb_blocked: Some(EcoBlock::PlacedWithoutPart),
        back_blocked: None,
        take: None,
        take_blocked: None,
        pcb_action: Some(CompareAction::RemoveFromBoard),
        schematic_action: None,
        direction: Direction::Skip,
        removes_from_board: false,
        removal_opted_in: false,
        jump: CompareJump {
            footprint: Some(footprint),
            ..CompareJump::default()
        },
    }
}

/// A row from one Update PCB row, and whether that row starts ticked.
/// `None` for a Net Blanket pour row (#2664): a pour is not a part or a net
/// the two documents disagree on, so the report leaves it to Update PCB.
fn eco_row(eco: &EcoRow) -> Option<(CompareRow, bool)> {
    let mut row = CompareRow {
        kind: CompareKind::ValueChange,
        object: CompareObject::Designator(String::new()),
        schematic: None,
        board: None,
        pcb: Some(eco.key.clone()),
        back: None,
        pcb_blocked: eco.blocked.clone(),
        back_blocked: None,
        take: None,
        take_blocked: None,
        pcb_action: None,
        schematic_action: None,
        direction: Direction::Skip,
        removes_from_board: false,
        removal_opted_in: false,
        jump: CompareJump::default(),
    };
    let (kind, action) = match &eco.change {
        EcoChange::AddFootprint { footprint } => {
            row.object = designator(&footprint.reference);
            row.schematic = Some(CompareValue::Part {
                value: footprint.value.clone(),
                footprint: footprint.footprint_id.clone(),
            });
            if let EcoKey::AddFootprint { sheet, part } = &eco.key {
                row.jump.part = Some(PartOccurrence {
                    sheet: sheet.clone(),
                    symbol: *part,
                });
            }
            (CompareKind::MissingOnBoard, CompareAction::AddToBoard)
        }
        EcoChange::Link {
            footprint,
            reference,
            link,
        } => {
            row.object = designator(reference);
            // The board holds the footprint; what it lacks is the link
            // (mockup row 162, #3059).
            row.schematic = text(reference.trim());
            row.board = Some(CompareValue::Unlinked);
            row.jump.footprint = Some(*footprint);
            row.jump.part = link.units.first().map(|unit| PartOccurrence {
                sheet: link.sheet.clone(),
                symbol: *unit,
            });
            (CompareKind::MissingOnBoard, CompareAction::LinkFootprint)
        }
        EcoChange::RemoveFootprint {
            footprint,
            reference,
        } => {
            row.object = designator(reference);
            row.board = text(reference.trim());
            row.jump.footprint = Some(*footprint);
            row.removes_from_board = true;
            (CompareKind::ExtraOnBoard, CompareAction::RemoveFromBoard)
        }
        EcoChange::ChangeFootprint {
            footprint,
            reference,
            from,
            with,
            ..
        } => {
            row.object = designator(reference);
            (row.schematic, row.board) = (text(&with.footprint_id), text(from));
            row.jump.footprint = Some(*footprint);
            (CompareKind::FootprintMismatch, CompareAction::SwapFootprint)
        }
        EcoChange::SetDesignator {
            footprint,
            from,
            to,
        } => {
            row.object = designator(to);
            (row.schematic, row.board) = (text(to), text(from));
            row.jump.footprint = Some(*footprint);
            (CompareKind::ValueChange, CompareAction::SetDesignator)
        }
        EcoChange::SetValue {
            footprint,
            reference,
            from,
            to,
        } => {
            row.object = designator(reference);
            (row.schematic, row.board) = (text(to), text(from));
            row.jump.footprint = Some(*footprint);
            (CompareKind::ValueChange, CompareAction::SetValue)
        }
        EcoChange::AddNet { name, .. } => {
            row.object = CompareObject::Net(name.clone());
            row.schematic = text(name);
            row.jump.schematic_net = Some(name.clone());
            (CompareKind::NetDifference, CompareAction::AddNet)
        }
        EcoChange::RemoveNet { name, .. } => {
            row.object = CompareObject::Net(name.clone());
            row.board = text(name);
            row.jump.board_net = Some(name.clone());
            row.removes_from_board = true;
            (CompareKind::NetDifference, CompareAction::RemoveNet)
        }
        EcoChange::RenameNet { from, to, .. } => {
            row.object = CompareObject::Net(to.clone());
            (row.schematic, row.board) = (text(to), text(from));
            row.jump.schematic_net = Some(to.clone());
            row.jump.board_net = Some(from.clone());
            (CompareKind::NetDifference, CompareAction::RenameNet)
        }
        EcoChange::PadNet {
            footprint,
            reference,
            pad_number,
            from,
            to,
            ..
        } => {
            row.object = CompareObject::Pin {
                reference: reference.trim().to_string(),
                pad: pad_number.clone(),
            };
            (row.schematic, row.board) = (net_value(to), net_value(from));
            row.jump.footprint = Some(*footprint);
            row.jump.schematic_net = net_name(to);
            row.jump.board_net = net_name(from);
            let action = match (from, to) {
                (None, _) => CompareAction::ConnectPin,
                (Some(_), None) => CompareAction::DisconnectPin,
                (Some(_), Some(_)) => CompareAction::MovePin,
            };
            (CompareKind::NetDifference, action)
        }
        EcoChange::AddPour { .. } | EcoChange::ChangePour { .. } | EcoChange::RemovePour { .. } => {
            return None;
        }
    };
    row.kind = kind;
    row.pcb_action = Some(action);
    Some((row, eco.default_on))
}

/// Add the Back Annotate row `key` to `row`, its pair.
fn pair(row: &mut CompareRow, change: &BackChange, key: BackKey, blocked: &Option<BackBlock>) {
    row.back = Some(key);
    row.back_blocked = blocked.clone();
    row.schematic_action = Some(back_action(change));
    if let Some(part) = back_part(change) {
        row.jump.part = Some(part);
    }
}

fn back_action(change: &BackChange) -> CompareAction {
    match change {
        BackChange::Designator { .. } => CompareAction::TakeBoardDesignator,
        BackChange::Value { .. } => CompareAction::TakeBoardValue,
        BackChange::Footprint { .. } => CompareAction::TakeBoardFootprint,
    }
}

fn back_part(change: &BackChange) -> Option<PartOccurrence> {
    match change {
        BackChange::Designator { sheet, units, .. } | BackChange::Value { sheet, units, .. } => {
            units.first().map(|unit| PartOccurrence {
                sheet: sheet.clone(),
                symbol: *unit,
            })
        }
        BackChange::Footprint { .. } => None,
    }
}

/// A row from a Back Annotate row no Update PCB row pairs with.
fn back_only_row(back: &BackRow) -> CompareRow {
    let (kind, object, schematic, board, footprint) = match &back.change {
        BackChange::Designator {
            footprint,
            from,
            to,
            ..
        } => (CompareKind::ValueChange, from, from, to, *footprint),
        BackChange::Value {
            footprint,
            reference,
            from,
            to,
            ..
        } => (CompareKind::ValueChange, reference, from, to, *footprint),
        BackChange::Footprint {
            footprint,
            reference,
            board,
            schematic,
            ..
        } => (
            CompareKind::FootprintMismatch,
            reference,
            schematic,
            board,
            *footprint,
        ),
    };
    let mut row = CompareRow {
        kind,
        object: designator(object),
        schematic: text(schematic),
        board: text(board),
        pcb: None,
        back: None,
        pcb_blocked: None,
        back_blocked: None,
        take: None,
        take_blocked: None,
        pcb_action: None,
        schematic_action: None,
        direction: Direction::Skip,
        removes_from_board: false,
        removal_opted_in: false,
        jump: CompareJump {
            footprint: Some(footprint),
            ..CompareJump::default()
        },
    };
    pair(&mut row, &back.change, back.key, &back.blocked);
    row
}

/// The take that would be `row`'s Update schematic: a footprint with no
/// part, a part with no footprint, a pad on another net (#2691). A link row
/// and a net-table row have none.
fn take_key(row: &CompareRow) -> Option<TakeKey> {
    match row.pcb.as_ref()? {
        EcoKey::RemoveFootprint(id) => Some(TakeKey::AddPart(*id)),
        EcoKey::AddFootprint { sheet, part } => Some(TakeKey::RemovePart {
            sheet: sheet.clone(),
            part: *part,
        }),
        EcoKey::PadNet { pad, .. } => Some(TakeKey::PadNet(*pad)),
        _ => None,
    }
}

/// Pair `row` with its take in `takes`, if there is one, with what Update
/// schematic does to it.
pub(super) fn pair_take(row: &mut CompareRow, takes: &TakeList) {
    let take = take_key(row).and_then(|key| takes.row(&key));
    row.take = take.map(|t| t.key.clone());
    row.take_blocked = take.and_then(|t| t.blocked.clone());
    let Some(take) = take else {
        if row.back.is_none() {
            row.schematic_action = None;
        }
        return;
    };
    row.schematic_action = Some(match &take.change {
        TakeChange::AddPart { .. } => CompareAction::AddToSchematic,
        TakeChange::RemovePart { .. } => CompareAction::RemoveFromSchematic,
        // The board's side wins: a pad on no net there disconnects the pin.
        TakeChange::PadNet(_) => match (&row.board, &row.schematic) {
            (Some(CompareValue::NoNet), _) => CompareAction::DisconnectPin,
            (_, Some(CompareValue::NoNet)) => CompareAction::ConnectPin,
            _ => CompareAction::MovePin,
        },
    });
}

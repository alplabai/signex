//! `delete_selection document=.. ids=<items>` (#2326): the items `ids` names,
//! by uuid, of an open sheet or board, as one undo step; never the person's
//! selection.

use std::path::Path;

use serde_json::{Value, json};
use signex_engine::pcb::{BoardItemId, placement, rooms};
use signex_engine::{Command, Engine};
use signex_i18n_ids::{Translatable, ids};
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::{
    AskedAs, BoardAnswer, BoardPlan, CommandCall, CommandPlan, PlanRefusal, RunShown, SheetAnswer,
    SheetPlan, named, targets,
};
use crate::app::core::operand_value::OperandValues;
use crate::app::document::DocumentKey;
use crate::app::state::DocumentState;

impl DocumentState {
    pub(super) fn plan_delete_selection(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let entry = named(call)?;
        let targets = targets(operands);
        let planned = match &entry.key {
            Some(DocumentKey::Schematic(path)) => (self.engines.get(path))
                .map(|engine| delete_on_sheet(engine, path, targets).map(CommandPlan::Sheet)),
            Some(DocumentKey::Pcb(path)) => (self.pcb_board(path))
                .map(|board| delete_on_board(board, path, targets).map(CommandPlan::Board)),
            _ => None,
        };
        planned.unwrap_or_else(|| {
            let reason = Translatable::new(ids::DELETE_DOCUMENT_NOT_OPEN);
            Err(PlanRefusal::Named(reason.arg("name", entry.name.clone())))
        })
    }
}

/// Delete the objects `targets` names on the sheet at `path`; a uuid that
/// names none refuses the whole command.
fn delete_on_sheet(
    engine: &Engine,
    path: &Path,
    targets: &[Uuid],
) -> Result<SheetPlan, PlanRefusal> {
    let items = targets
        .iter()
        .map(|id| (engine.item_by_uuid(*id)).ok_or_else(|| unknown_on_sheet(*id)))
        .collect::<Result<Vec<_>, _>>()
        .map_err(PlanRefusal::Named)?;
    Ok(SheetPlan {
        sheet: path.to_path_buf(),
        commands: vec![Command::DeleteSelection { items }],
        answer: SheetAnswer::Planned(answer(path, targets)),
        shown: RunShown::ONE_EDIT,
        asked: AskedAs::Click,
        notices: Vec::new(),
    })
}

/// Delete the items and rooms `targets` names on the board at `path`; a
/// room's parts stay (#2693). The refusals are the placement's own (a locked
/// or read-only footprint) and the rooms' (a locked room), in their words.
fn delete_on_board(
    board: &PcbBoard,
    path: &Path,
    targets: &[Uuid],
) -> Result<BoardPlan, PlanRefusal> {
    let mut items = Vec::with_capacity(targets.len());
    let mut room_ids = Vec::new();
    for id in targets {
        if let Some(item) = BoardItemId::on_board(board, *id) {
            items.push(item);
        } else if board.rooms.iter().any(|room| room.uuid == *id) {
            room_ids.push(*id);
        } else {
            let reason = Translatable::new(ids::BOARD_TARGET_UNKNOWN).arg("id", id.to_string());
            return Err(PlanRefusal::Named(reason));
        }
    }
    // Rooms alone skip the placement, which refuses an empty item list.
    let mut commands = if items.is_empty() && !room_ids.is_empty() {
        Vec::new()
    } else {
        placement::delete_commands(board, items).map_err(|refusal| refusal.to_string())?
    };
    commands
        .extend(rooms::remove_commands(board, &room_ids).map_err(|refusal| refusal.to_string())?);
    Ok(BoardPlan {
        board: path.to_path_buf(),
        commands,
        label: None,
        refused_as: None,
        logs_refusal: false,
        notices: Vec::new(),
        answer: BoardAnswer::Planned(answer(path, targets)),
    })
}

/// The answer: the document, the items named and whether it changed.
pub(super) fn answer(path: &Path, targets: &[Uuid]) -> Value {
    json!({ "document": path, "ids": targets, "changed": false })
}

/// The refusal of a uuid that names nothing on the sheet.
pub(super) fn unknown_on_sheet(id: Uuid) -> Translatable {
    Translatable::new(ids::SHEET_TARGET_UNKNOWN).arg("id", id.to_string())
}

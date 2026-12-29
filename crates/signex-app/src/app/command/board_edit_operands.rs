//! What the board edits run by naming the board share: the board `document`
//! names, never the active tab, and the operands they read. The edits that
//! moved into the core read the same in `state/commands/board.rs`.

use std::path::PathBuf;

use iced::Task;
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::Signex;
use crate::app::document::DocumentKey;

pub(super) use super::Ran;
pub(super) use super::operand_handlers::refused;
pub(super) use crate::app::core::typed_mm::mm_corners;
pub(crate) use crate::app::core::typed_mm::mm_points;

pub(super) fn answered(value: serde_json::Value) -> Ran {
    (CommandOutcome::Answered(value), Task::none())
}

/// The path of the open board `args` names.
pub(super) fn named_board(app: &Signex, args: &CommandArgs, what: &str) -> Result<PathBuf, String> {
    let Some(OperandValue::Document(target)) = args.operand("document") else {
        return Err(format!("{what} needs the operand `document`"));
    };
    let entry = app.resolve_document_target(target)?;
    match entry.key {
        Some(DocumentKey::Pcb(path)) if app.document_state.board_engine(&path).is_some() => {
            Ok(path)
        }
        Some(DocumentKey::Pcb(_)) | None => {
            Err(format!("{} is not open; open it first", entry.name))
        }
        Some(_) => Err(format!(
            "{what} acts on a board, and {} is a {}",
            entry.name,
            entry.kind.as_str()
        )),
    }
}

pub(super) fn text<'a>(args: &'a CommandArgs, name: &str) -> Option<&'a str> {
    match args.operand(name) {
        Some(OperandValue::Text(text)) => Some(text.as_str()),
        _ => None,
    }
}

/// `ids`: the items, as the operand parser read them.
pub(super) fn uuids(args: &CommandArgs) -> Result<Vec<Uuid>, &'static str> {
    args.targets("ids")
        .map(<[Uuid]>::to_vec)
        .ok_or("the operand `ids` is needed")
}

pub(super) fn board<'a>(app: &'a Signex, path: &std::path::Path) -> Option<&'a PcbBoard> {
    app.document_state.pcb_board(path)
}

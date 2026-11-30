//! Storing a board's via types with its layer stack (#2576, mockup row
//! 105): the Via Types sub-tab stores a type derived from the board's vias,
//! removes a stored one, or sets a stored type's IPC-4761 protection. Each
//! is built here as the commands of one undo step; the stack's list goes
//! to the board as one `SetViaTypes`.

use signex_types::pcb::PcbBoard;
use signex_types::pcb_stack::StackViaType;
use signex_types::pcb_via_protection::ViaProtection;

use super::BoardCommand;
use super::primitive_edit::{PrimitiveEditRefusal, ViaEdit, via_edit_command};
use super::via_types::{ViaTypeKey, type_of, via_types};

/// The via types the board's stack stores now.
fn stored_list(board: &PcbBoard) -> Vec<StackViaType> {
    board
        .stackup
        .as_ref()
        .map(|s| s.via_types.clone())
        .unwrap_or_default()
}

/// The command storing the derived type `key` after the stored ones;
/// `None` when the board has no such derived type (it is stored already,
/// or gone).
pub fn store_type_command(board: &PcbBoard, key: ViaTypeKey) -> Option<BoardCommand> {
    let def = via_types(board)
        .into_iter()
        .find(|t| t.stored.is_none() && t.key() == key)?;
    let mut types = stored_list(board);
    types.push(def.to_stack());
    Some(BoardCommand::SetViaTypes { types })
}

/// The command removing the stored type `key`; `None` when no stored type
/// has that key. Its vias keep their span, size and protection: they read
/// as a type derived from them.
pub fn remove_type_command(board: &PcbBoard, key: ViaTypeKey) -> Option<BoardCommand> {
    let index = via_types(board)
        .into_iter()
        .find(|t| t.key() == key)?
        .stored?;
    let mut types = stored_list(board);
    types.remove(index);
    Some(BoardCommand::SetViaTypes { types })
}

/// The commands setting the stored type `key`'s protection to
/// `protection`, and with it every via of that type that is not locked: a
/// locked via keeps its own and reads as a type derived from it. Empty when
/// nothing changes or no stored type has that key.
pub fn type_protection_commands(
    board: &PcbBoard,
    key: ViaTypeKey,
    protection: ViaProtection,
) -> Result<Vec<BoardCommand>, PrimitiveEditRefusal> {
    let types = via_types(board);
    let Some(at) = types.iter().position(|t| t.key() == key) else {
        return Ok(Vec::new());
    };
    let Some(index) = types[at].stored else {
        return Ok(Vec::new());
    };
    let mut stored = stored_list(board);
    if stored[index].protection == protection {
        return Ok(Vec::new());
    }
    stored[index].protection = protection;
    let vias: Vec<uuid::Uuid> = board
        .vias
        .iter()
        .filter(|v| !v.locked && type_of(&types, v) == Some(at))
        .map(|v| v.uuid)
        .collect();
    let mut commands = vec![BoardCommand::SetViaTypes { types: stored }];
    if !vias.is_empty() {
        commands.extend(via_edit_command(
            board,
            &vias,
            ViaEdit::Protection(protection),
        )?);
    }
    Ok(commands)
}

#[cfg(test)]
#[path = "via_type_store_tests.rs"]
mod tests;

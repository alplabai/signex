//! A polygon room's corners edited on the board canvas (#2693): one corner
//! dragged, one added on an edge or one removed, each an `EditRoom` with the
//! new outline, so it is one undo step with an exact inverse.

use signex_types::pcb::room::{CornerEdit, ROOM_MIN_CORNERS};
use signex_types::pcb::{PcbBoard, RoomOutline};
use uuid::Uuid;

use super::index_of;
use crate::pcb::command::BoardCommand;
use crate::pcb::error::BoardCommandError;

/// The command that makes `edit` on the corners of room `id`; `None` when
/// the edit leaves the outline as it is. Refused for a room not on the
/// board, a locked room, a rectangle room (its corners are its fields), a
/// removal that would leave fewer than three corners, and an edit the
/// polygon cannot take (a corner that is not there, a point that is not
/// finite, a corner on the one next to it).
pub fn corner_edit(
    board: &PcbBoard,
    id: Uuid,
    edit: CornerEdit,
) -> Result<Option<BoardCommand>, BoardCommandError> {
    let room = &board.rooms[index_of(board, id)?];
    if room.locked {
        return Err(BoardCommandError::RoomLocked(id));
    }
    let RoomOutline::Polygon(corners) = &room.outline else {
        return Err(BoardCommandError::RoomInvalid { field: "shape" });
    };
    if matches!(edit, CornerEdit::Remove { .. }) && corners.len() <= ROOM_MIN_CORNERS {
        return Err(BoardCommandError::RoomTooFewCorners(id));
    }
    let outline = room
        .outline
        .with_corner_edit(edit)
        .ok_or(BoardCommandError::RoomInvalid { field: "outline" })?;
    if outline == room.outline {
        return Ok(None);
    }
    let mut edited = room.clone();
    edited.outline = outline;
    Ok(Some(BoardCommand::EditRoom {
        room: Box::new(edited),
    }))
}

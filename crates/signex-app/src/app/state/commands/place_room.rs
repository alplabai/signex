//! `place_board_room` (#2457, #2935): a room drawn on a named board, as one
//! undo step. Place ▸ Room's second corner runs it with the same operands.
//! See `docs/CLI.md`, "Rooms and placement".

use serde_json::json;
use signex_engine::pcb::BoardCommand;
use signex_i18n_ids::{Translatable, ids};
use signex_types::object_id::IdSource as _;
use signex_types::pcb::room::{PLACED_ROOM_PREFIX, next_room_name, palette_colour};
use signex_types::pcb::{PcbBoard, Room, RoomLayer, RoomSource};
use signex_types::schematic::InstancePath;
use uuid::Uuid;

use super::board::{BoardAnswer, BoardPlan};
use super::board_rooms::{document_of, outline, refused_why, text};
use super::{CommandCall, CommandPlan, PlanRefusal, room_answer};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;

impl DocumentState {
    /// `place_board_room document=.. (start=x,y end=x,y | corners=..) name=?
    /// sheet=? side=?`: answered with the room as the board holds it.
    pub(super) fn plan_place_board_room(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.output_board(call, operands).map_err(refused_why)?;
        let id = (&call.ids).next_id();
        let room = room_of(board, operands, id).map_err(PlanRefusal::Named)?;
        let add = BoardCommand::AddRoom {
            room: Box::new(room),
        };
        Ok(CommandPlan::Board(BoardPlan {
            board: path,
            commands: vec![add],
            label: Some(ids::ROOMS_UNDO_PLACE),
            refused_as: Some(ids::ROOMS_REFUSED),
            logs_refusal: false,
            notices: Vec::new(),
            answer: BoardAnswer::read(move |path, engine, _| {
                let board = engine.board();
                let placed = board.rooms.iter().find(|r| r.uuid == id);
                json!({
                    "document": document_of(path),
                    "room": placed.map(|r| room_answer::room(r, board)),
                })
            }),
        }))
    }
}

/// The room `id` the operands describe on `board`; without a `name` it is
/// the next free `Room N`, in every UI language (#2737).
fn room_of(board: &PcbBoard, operands: &OperandValues, id: Uuid) -> Result<Room, Translatable> {
    let outline = outline(board, operands)?;
    let name = match text(operands, "name") {
        Some(name) if board.rooms.iter().any(|r| r.name == name) => {
            return Err(Translatable::new(ids::ROOMS_NAME_TAKEN).arg("room", name.to_string()));
        }
        Some(name) => name.to_string(),
        None => next_room_name(&board.rooms, PLACED_ROOM_PREFIX),
    };
    let colour = palette_colour(board.rooms.len());
    let mut room = Room::drawn(id, name, colour, outline);
    if let Some(raw) = text(operands, "sheet") {
        let sheet = InstancePath::parse(raw)
            .filter(|s| !s.is_root())
            .ok_or_else(|| Translatable::new(ids::ROOMS_BAD_SHEET).arg("sheet", raw.to_string()))?;
        room.source = Some(RoomSource {
            sheet,
            channel: None,
        });
    }
    if let Some(layer) = side(operands)? {
        room.layer = layer;
    }
    Ok(room)
}

/// The `side` operand; `None` when it was not given.
pub(crate) fn side(operands: &OperandValues) -> Result<Option<RoomLayer>, Translatable> {
    let Some(token) = text(operands, "side") else {
        return Ok(None);
    };
    RoomLayer::from_token(token)
        .map(Some)
        .ok_or_else(|| Translatable::new(ids::ROOMS_BAD_SIDE).arg("side", token.to_string()))
}

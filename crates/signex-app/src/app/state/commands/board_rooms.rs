//! The rooms commands (#2457, #2935): Arrange in Room, `set_board_room`,
//! and what the rooms commands share to read a room and an outline from
//! operands. A move of a room carries its unlocked member parts, as
//! dragging it does; a new size or shape leaves the parts where they are,
//! as dragging a corner does. See `docs/CLI.md`, "Rooms and placement".

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_engine::pcb::BoardCommand;
use signex_engine::pcb::rooms::arrange_room;
use signex_i18n_ids::{MessageId, Translatable, ids};
use signex_types::format::mm_as_stored_nm;
use signex_types::pcb::{PcbBoard, Point, Room, RoomOutline};
use uuid::Uuid;

use super::board::{BoardAnswer, BoardPlan};
use super::{CommandCall, CommandPlan, PlanRefusal, room_answer};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::core::typed_mm::mm_points;
use crate::app::state::DocumentState;

impl DocumentState {
    /// `arrange_in_room document=.. room=<name or uuid>`: the room's unlocked
    /// parts packed inside it as one undo step, answered with each part moved
    /// and the parts that did not fit.
    pub(super) fn plan_arrange_in_room(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.output_board(call, operands).map_err(refused_why)?;
        let room = operand_room(board, operands)?;
        let arranged = arrange_room(room, board);
        let answer = json!({
            "document": document_of(&path),
            "room": room.name,
            "moved": room_answer::moves(board, &arranged.moves),
            "outside": room_answer::designators(board, &arranged.outside),
        });
        let commands = (arranged.moves.into_iter())
            .map(|(footprint, to)| BoardCommand::MoveFootprint { footprint, to })
            .collect();
        Ok(room_step(path, commands, ids::ROOMS_UNDO_ARRANGE, answer))
    }

    /// `set_board_room document=.. room=<name or uuid> [start=x,y end=x,y |
    /// corners=..] [locked=true|false] [dry_run=true]`: answered with the room
    /// as it is left and the parts it carried. Nothing is run when the room
    /// already is as asked or `dry_run` is `true`.
    pub(super) fn plan_set_board_room(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.output_board(call, operands).map_err(refused_why)?;
        let room = operand_room(board, operands)?;
        let commands = commands_for(board, room, operands).map_err(PlanRefusal::Named)?;
        // What the commands leave, worked out on a copy, so a dry run and a
        // run answer alike and a refusal by the engine changes nothing.
        let mut after = board.clone();
        for command in &commands {
            (command.clone().apply(&mut after)).map_err(|why| refused_why(why.to_string()))?;
        }
        let dry_run = flag(operands, "dry_run").unwrap_or(false);
        let left = after.rooms.iter().find(|r| r.uuid == room.uuid);
        let answer = json!({
            "document": document_of(&path),
            "dry_run": dry_run,
            "changed": !commands.is_empty(),
            "room": left.map(|r| room_answer::room(r, &after)),
            "moved": parts_moved(board, &after),
        });
        let label = match commands.as_slice() {
            [BoardCommand::MoveRoom { .. }] => ids::ROOMS_UNDO_MOVE,
            _ => ids::ROOMS_UNDO_EDIT,
        };
        let commands = if dry_run { Vec::new() } else { commands };
        Ok(room_step(path, commands, label, answer))
    }
}

/// The plan of `commands` as one undo step of the rooms commands.
pub(super) fn room_step(
    board: PathBuf,
    commands: Vec<BoardCommand>,
    label: MessageId,
    answer: Value,
) -> CommandPlan {
    CommandPlan::Board(BoardPlan {
        board,
        commands,
        label: Some(label),
        refused_as: Some(ids::ROOMS_REFUSED),
        answer: BoardAnswer::Planned(answer),
    })
}

/// A refusal in Room Properties' words.
fn why(reason: String) -> Translatable {
    Translatable::new(ids::ROOMS_REFUSED).arg("why", reason)
}

/// A refusal whose reason the board, the engine or the document lookup
/// wrote, as Room Properties says it.
pub(super) fn refused_why(reason: String) -> PlanRefusal {
    PlanRefusal::Named(why(reason))
}

pub(super) fn document_of(path: &Path) -> String {
    path.display().to_string()
}

/// The trimmed text operand `name`; `None` when it is left out or blank.
pub(crate) fn text<'a>(operands: &'a OperandValues, name: &str) -> Option<&'a str> {
    match operands.get(name) {
        Some(OperandValue::Text(text)) => Some(text.trim()).filter(|t| !t.is_empty()),
        _ => None,
    }
}

pub(crate) fn flag(operands: &OperandValues, name: &str) -> Option<bool> {
    match operands.get(name) {
        Some(OperandValue::Bool(on)) => Some(*on),
        _ => None,
    }
}

fn point(operands: &OperandValues, name: &str) -> Option<Point> {
    match operands.get(name) {
        Some(OperandValue::Point(x, y)) => Some(Point::new(*x, *y)),
        _ => None,
    }
}

/// The room of `board` the operand `room` names.
fn operand_room<'a>(
    board: &'a PcbBoard,
    operands: &OperandValues,
) -> Result<&'a Room, PlanRefusal> {
    named_room(board, text(operands, "room").unwrap_or_default()).map_err(PlanRefusal::Named)
}

/// The room of `board` that `named` names: its uuid, else its name.
pub(super) fn named_room<'a>(board: &'a PcbBoard, named: &str) -> Result<&'a Room, Translatable> {
    if board.rooms.is_empty() {
        return Err(Translatable::new(ids::ROOMS_NO_ROOMS));
    }
    let by_id = Uuid::parse_str(named).ok();
    board
        .rooms
        .iter()
        .find(|r| Some(r.uuid) == by_id)
        .or_else(|| board.rooms.iter().find(|r| r.name == named))
        .ok_or_else(|| Translatable::new(ids::ROOMS_UNKNOWN_ROOM).arg("room", named.to_string()))
}

/// `<x>,<y>;<x>,<y>;..` in mm, three corners or more.
fn corners(text: &str) -> Option<Vec<Point>> {
    mm_points(text).filter(|points| points.len() >= 3)
}

/// The outline `start` and `end`, or `corners`, give in the board's frame
/// (its origin, Y up, #2985), as the model stores it. An outline the board
/// file cannot store, a corner or a rectangle's width or height, is
/// refused (#3044).
pub(crate) fn outline(
    board: &PcbBoard,
    operands: &OperandValues,
) -> Result<RoomOutline, Translatable> {
    let origin = board.options.origin;
    let (start, end) = (point(operands, "start"), point(operands, "end"));
    let outline = match (start, end, text(operands, "corners")) {
        (Some(a), Some(b), None) => {
            RoomOutline::rect_between(origin.from_user(a), origin.from_user(b))
        }
        (None, None, Some(raw)) => {
            let points = corners(raw).ok_or_else(|| {
                Translatable::new(ids::ROOMS_BAD_CORNERS).arg("corners", raw.to_string())
            })?;
            RoomOutline::Polygon(points.into_iter().map(|p| origin.from_user(p)).collect())
        }
        _ => return Err(Translatable::new(ids::ROOMS_OUTLINE_NEEDED)),
    };
    if !outline.is_finite() || !outline.has_area() {
        return Err(Translatable::new(ids::ROOMS_NO_AREA));
    }
    if !storable(&outline) {
        return Err(Translatable::new(ids::ROOMS_OUT_OF_RANGE));
    }
    Ok(outline)
}

/// Whether the board file can store `outline`: every length it saves (a
/// rectangle's corner, width and height, a polygon's corners) and the far
/// corner of a rectangle.
pub(crate) fn storable(outline: &RoomOutline) -> bool {
    let stored = |mm: f64| mm_as_stored_nm(mm).is_some();
    match outline {
        RoomOutline::Rect {
            x_mm,
            y_mm,
            w_mm,
            h_mm,
        } => [*x_mm, *y_mm, *w_mm, *h_mm, x_mm + w_mm, y_mm + h_mm]
            .into_iter()
            .all(stored),
        RoomOutline::Polygon(points) => points.iter().all(|p| stored(p.x) && stored(p.y)),
    }
}

/// The commands that give `room` what the operands ask: the move first
/// (it carries the parts), then one edit for a new shape and the lock.
fn commands_for(
    board: &PcbBoard,
    room: &Room,
    operands: &OperandValues,
) -> Result<Vec<BoardCommand>, Translatable> {
    let sized = ["start", "end", "corners"]
        .iter()
        .any(|name| operands.contains_key(*name));
    let wanted = sized.then(|| outline(board, operands)).transpose()?;
    let locked = flag(operands, "locked");
    if wanted.is_none() && locked.is_none() {
        let reason = "nothing to set: give `start` and `end`, `corners` or `locked`";
        return Err(why(reason.to_string()));
    }
    let mut target = room.clone();
    let mut commands = Vec::new();
    let mut moved = room.outline.clone();
    if let Some(new) = wanted.filter(|new| *new != room.outline) {
        if room.locked {
            let reason = format!("{} is locked; set `locked=false` first", room.name);
            return Err(why(reason));
        }
        let (Some(from), Some(to)) = (room.outline.bounds(), new.bounds()) else {
            return Err(why(format!("{} has no outline", room.name)));
        };
        let (dx, dy) = (to.x_mm - from.x_mm, to.y_mm - from.y_mm);
        if dx != 0.0 || dy != 0.0 {
            let to = Point::new(to.x_mm, to.y_mm);
            commands.push(BoardCommand::MoveRoom {
                room: room.uuid,
                to,
            });
            moved = room.outline.translated(dx, dy);
        }
        target.outline = new;
    }
    target.locked = locked.unwrap_or(room.locked);
    if target.outline != moved || target.locked != room.locked {
        commands.push(BoardCommand::EditRoom {
            room: Box::new(target),
        });
    }
    Ok(commands)
}

/// The parts of `before` that sit elsewhere on `after`, as the commands
/// answer a move.
fn parts_moved(before: &PcbBoard, after: &PcbBoard) -> Vec<Value> {
    let moves: Vec<(Uuid, Point)> = after
        .footprints
        .iter()
        .filter(|fp| {
            let old = before.footprints.iter().find(|o| o.uuid == fp.uuid);
            old.is_some_and(|old| old.position != fp.position)
        })
        .map(|fp| (fp.uuid, fp.position))
        .collect();
    room_answer::moves(before, &moves)
}

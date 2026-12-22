//! `set_board_room` from its operands: a room moved or reshaped, or locked
//! or unlocked, through the engine's `MoveRoom` and `EditRoom` as one undo
//! step, or only reported with `dry_run=true`. A move carries the room's
//! unlocked member parts, as dragging the room does; a new size or shape
//! leaves the parts where they are, as dragging a corner does. See
//! `docs/CLI.md`, "Rooms and placement".

use iced::Task;
use serde_json::{Value, json};
use signex_engine::pcb::BoardCommand;
use signex_i18n::{Translatable, ids};
use signex_types::pcb::{PcbBoard, Point, Room};
use uuid::Uuid;

use super::answer;
use super::operands::{Ran, flag, named_room, outline, refused, refused_why, text};
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};

/// A refusal in Room Properties' words.
fn why(reason: impl Into<String>) -> Translatable {
    Translatable::new(ids::ROOMS_REFUSED).arg("why", reason.into())
}

/// The commands that give `room` what the operands ask: the move first
/// (it carries the parts), then one edit for a new shape and the lock.
fn commands_for(
    board: &PcbBoard,
    room: &Room,
    args: &CommandArgs,
) -> Result<Vec<BoardCommand>, Translatable> {
    let sized = ["start", "end", "corners"]
        .iter()
        .any(|name| args.operand(name).is_some());
    let wanted = if sized {
        Some(outline(board, args)?)
    } else {
        None
    };
    let locked = flag(args, "locked");
    if wanted.is_none() && locked.is_none() {
        return Err(why(
            "nothing to set: give `start` and `end`, `corners` or `locked`",
        ));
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
    answer::moves(before, &moves)
}

/// `set_board_room document=.. room=<name or uuid> [start=x,y end=x,y |
/// corners=..] [locked=true|false] [dry_run=true]`: answered with the room
/// as it is left and the parts it carried. Nothing changes, and no undo step
/// is made, when the room already is as asked or `dry_run` is `true`.
pub(crate) fn set_board_room_by_operands(app: &mut Signex, args: &CommandArgs) -> Ran {
    let path = match app.named_output_board(args) {
        Ok(path) => path,
        Err(why) => return refused_why(why),
    };
    let Some(board) = app.document_state.pcb_board(&path) else {
        return refused_why("the board is not open");
    };
    let room = match named_room(board, text(args, "room").unwrap_or_default()) {
        Ok(room) => room.clone(),
        Err(reason) => return refused(reason),
    };
    let commands = match commands_for(board, &room, args) {
        Ok(commands) => commands,
        Err(reason) => return refused(reason),
    };
    // What the commands leave, worked out on a copy, so a dry run and a
    // run answer alike and a refusal by the engine changes nothing.
    let mut after = board.clone();
    for command in &commands {
        if let Err(why) = command.clone().apply(&mut after) {
            return refused_why(why.to_string());
        }
    }
    let answer = json!({
        "document": path.display().to_string(),
        "dry_run": matches!(args.operand("dry_run"), Some(OperandValue::Bool(true))),
        "changed": !commands.is_empty(),
        "room": after.rooms.iter().find(|r| r.uuid == room.uuid).map(|r| answer::room(r, &after)),
        "moved": parts_moved(board, &after),
    });
    let dry_run = answer["dry_run"] == json!(true);
    if !dry_run && !commands.is_empty() {
        let label = match commands.as_slice() {
            [BoardCommand::MoveRoom { .. }] => ids::ROOMS_UNDO_MOVE,
            _ => ids::ROOMS_UNDO_EDIT,
        };
        if let Err(why) = app.run_room_step(&path, commands, label) {
            return refused_why(why);
        }
    }
    (CommandOutcome::Answered(answer), Task::none())
}

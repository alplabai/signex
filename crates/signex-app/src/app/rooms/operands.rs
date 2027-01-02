//! `create_rooms_from_sheets` from its operands (#2457, #2935): what a
//! script or the CLI runs. It names its board with `document`, reads the
//! project's sheets off the UI thread first, runs the edit the dialog's
//! Create runs as one undo step and answers when that landed. The other
//! rooms commands plan in the core (`state/commands/place_room.rs`,
//! `board_rooms.rs`, `auto_place.rs`). See `docs/CLI.md`, "Rooms and
//! placement".

use std::path::{Path, PathBuf};

use crate::app::engine_ids::app_ids;
use iced::Task;
use serde_json::json;
use signex_engine::pcb::rooms::{PlanShape, RoomOptions, plan_rooms_from_sheets};
use signex_i18n::{Translatable, ids};
use uuid::Uuid;

use super::CreateRoomsMsg;
use super::read_sheets::{self, Told};
use crate::app::agent::WaitingCommand;
use crate::app::command::queries::{Purpose, chosen_reads, edit_settled};
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::state::commands::place_room::side;
use crate::app::state::commands::rooms_from_sheets::{RoomSheets, sheets_for_rooms};
use crate::app::state::commands::{board_rooms, room_answer as answer};
use crate::app::state::queries;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

pub(super) type Ran = (CommandOutcome, Task<Message>);

const ID: &str = "create_rooms_from_sheets";

/// A refusal with its catalog message.
pub(super) fn refused(reason: Translatable) -> Ran {
    (CommandOutcome::Disabled { reason }, Task::none())
}

/// A refusal whose reason the board, the engine or the document lookup
/// wrote, as Room Properties says it.
pub(super) fn refused_why(why: impl Into<String>) -> Ran {
    refused(Translatable::new(ids::ROOMS_REFUSED).arg("why", why.into()))
}

/// The trimmed text operand `name`; `None` when it is left out or blank.
fn text<'a>(args: &'a CommandArgs, name: &str) -> Option<&'a str> {
    board_rooms::text(args.operand_values(), name)
}

fn flag(args: &CommandArgs, name: &str) -> Option<bool> {
    queries::flag(args.operand_values(), name)
}

fn document_of(path: &Path) -> String {
    path.display().to_string()
}

/// What a `create_rooms_from_sheets` run with operands asks for: the
/// dialog's options and the rooms to make by name (`None`: every room).
#[derive(Debug, Clone, PartialEq)]
pub struct RoomsRequest {
    pub(crate) options: RoomOptions,
    pub(crate) only: Option<Vec<String>>,
}

/// Create Rooms from Sheets' request from the operands, over the dialog's
/// defaults.
fn rooms_request(args: &CommandArgs) -> Result<RoomsRequest, Translatable> {
    let only = text(args, "rooms").map(|list| {
        list.split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_string)
            .collect()
    });
    Ok(RoomsRequest {
        options: room_options(args)?,
        only,
    })
}

fn room_options(args: &CommandArgs) -> Result<RoomOptions, Translatable> {
    let mut options = RoomOptions::default();
    if let Some(OperandValue::Length(mm)) = args.operand("margin") {
        options.margin_mm = *mm;
    }
    if let Some(shape) = text(args, "shape") {
        options.shape = match shape {
            "around_parts" => PlanShape::AroundParts,
            "even_grid" => PlanShape::EvenGrid,
            other => {
                return Err(Translatable::new(ids::ROOMS_BAD_SHAPE).arg("shape", other.to_string()));
            }
        };
    }
    if let Some(layer) = side(args.operand_values())? {
        options.layer = layer;
    }
    options.move_parts = flag(args, "move_parts").unwrap_or(options.move_parts);
    options.keep_rule = flag(args, "keep_parts_inside").unwrap_or(options.keep_rule);
    options.replace_same_name = flag(args, "replace").unwrap_or(options.replace_same_name);
    Ok(options)
}

/// `create_rooms_from_sheets document=.. margin=? shape=? side=?
/// move_parts=? keep_parts_inside=? replace=? rooms=?`: the project's
/// sheets are read off the UI thread, then the rooms are made as one undo
/// step and the command is answered ([`CommandOutcome::Deferred`]). It waits
/// while the project changes, and reads again when it changed before the
/// rooms are made (#4445). With `rooms`, which its caller chose by an earlier
/// read, it is refused instead. The dialog's Create hands over the sheets it
/// read (`EditReads::room_sheets`) and it runs on them at once.
pub(crate) fn create_rooms_by_operands(app: &mut Signex, args: &CommandArgs) -> Ran {
    let (path, request) = match asked_for(app, args) {
        Ok(asked) => asked,
        Err(reason) => return refused(reason),
    };
    // The dialog's Create hands over the sheets it read (#2987), and asked
    // whether they still count.
    let given = app.document_state.agent_edits.reads.as_ref();
    if let Some(sheets) = given.and_then(|reads| reads.room_sheets.clone()) {
        let outcome = match app.make_rooms_from_sheets(&path, Ok(sheets), &request) {
            Ok(answer) => CommandOutcome::Answered(answer),
            Err(reason) => CommandOutcome::Disabled { reason },
        };
        return (outcome, Task::none());
    }
    let read = super::settled::sheets_read(&app.document_state, &path);
    let command = match AppCommandId::new(ID) {
        Ok(command) => command,
        Err(why) => return refused_why(why),
    };
    let purpose = match chosen_reads(ID, args) {
        Some(_) => Purpose::Choice,
        None => Purpose::Change,
    };
    edit_settled(app, (&command, args), read, purpose, |app| {
        read_and_make(app, args)
    })
}

/// The board `args` name and the rooms they ask for on it.
fn asked_for(app: &Signex, args: &CommandArgs) -> Result<(PathBuf, RoomsRequest), Translatable> {
    let path = app
        .named_output_board(args)
        .map_err(|why| Translatable::new(ids::ROOMS_REFUSED).arg("why", why))?;
    Ok((path, rooms_request(args)?))
}

/// Read the sheets for the rooms `args` ask for.
fn read_and_make(app: &mut Signex, args: &CommandArgs) -> Ran {
    let (path, request) = match asked_for(app, args) {
        Ok(asked) => asked,
        Err(reason) => return refused(reason),
    };
    let Some((plan, project_dir, _)) = app.room_sheet_source(&path) else {
        let board = path.file_name().map_or_else(
            || document_of(&path),
            |name| name.to_string_lossy().into_owned(),
        );
        return refused(Translatable::new(ids::ROOMS_BOARD_NO_PROJECT).arg("board", board));
    };
    let command = match AppCommandId::new(ID) {
        Ok(command) => command,
        Err(why) => return refused_why(why),
    };
    // Who asks settles the words only, not which sheets are read.
    let told = match app.is_confined() {
        true => Told::Cause,
        false => Told::InFull,
    };
    let read = move || read_sheets::read(&plan, &project_dir, told);
    let waiting = app.wait_for_command(&command, args);
    let ticket = waiting.ticket;
    let task = read_sheets_for(read, waiting, path, request);
    (CommandOutcome::Deferred { ticket }, task)
}

/// Run `read`, the sheets for a command run with operands, on a worker; the
/// command is answered when they land (`CreateRoomsMsg::SheetsReadFor`).
fn read_sheets_for(
    read: impl FnOnce() -> Result<RoomSheets, String> + Send + 'static,
    waiting: WaitingCommand,
    board: PathBuf,
    request: RoomsRequest,
) -> Task<Message> {
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(read)
                .await
                .unwrap_or_else(|e| Err(format!("the worker stopped: {e}")))
        },
        move |result| {
            Message::from(CreateRoomsMsg::SheetsReadFor {
                waiting: Box::new(waiting),
                board,
                request: Box::new(request),
                result,
            })
        },
    )
}

impl Signex {
    /// The sheets for a command run with operands landed: make the rooms
    /// and answer its caller.
    pub(super) fn finish_rooms_from_sheets(
        &mut self,
        waiting: WaitingCommand,
        board: PathBuf,
        request: Box<RoomsRequest>,
        result: Result<RoomSheets, String>,
    ) -> Task<Message> {
        let target = board.clone();
        self.finish_waiting_command(waiting, &target, move |app| {
            match app.make_rooms_from_sheets(&board, result, &request) {
                Ok(answer) => CommandOutcome::Answered(answer),
                Err(reason) => CommandOutcome::Disabled { reason },
            }
        })
    }

    /// The rooms `sheets` get on the board at `path` as one undo step, as
    /// the dialog's Create makes the ticked ones; the rooms made, the parts
    /// moved, the names kept or replaced and the sheets not read that no
    /// room needs. Nothing changes when [`sheets_for_rooms`] refuses.
    fn make_rooms_from_sheets(
        &mut self,
        path: &Path,
        sheets: Result<RoomSheets, String>,
        request: &RoomsRequest,
    ) -> Result<serde_json::Value, Translatable> {
        let RoomSheets { placed, unread } = sheets_for_rooms(sheets)?;
        let not_open = || Translatable::new(ids::ROOMS_REFUSED).arg("why", "the board is not open");
        let board = self.document_state.pcb_board(path).ok_or_else(not_open)?;
        let mut plan = plan_rooms_from_sheets(board, &placed, &request.options, &mut app_ids());
        if let Some(only) = &request.only {
            plan.retain_rooms(|name| only.iter().any(|n| n == name));
        }
        let moved = answer::moves(board, &plan.moves);
        let replaced: Vec<String> = plan
            .rooms
            .iter()
            .filter_map(|p| p.replaces)
            .filter_map(|id| board.rooms.iter().find(|r| r.uuid == id))
            .map(|r| r.name.clone())
            .collect();
        let made: Vec<Uuid> = plan.rooms.iter().map(|p| p.room.uuid).collect();
        let commands = plan.commands();
        if !commands.is_empty() {
            self.run_room_step(path, commands, ids::ROOMS_UNDO_CREATE)
                .map_err(|why| Translatable::new(ids::ROOMS_REFUSED).arg("why", why))?;
        }
        let board = self.document_state.pcb_board(path).ok_or_else(not_open)?;
        let rooms: Vec<serde_json::Value> = made
            .iter()
            .filter_map(|id| board.rooms.iter().find(|r| r.uuid == *id))
            .map(|r| answer::room(r, board))
            .collect();
        Ok(json!({
            "document": document_of(path),
            "rooms": rooms,
            "moved": moved,
            "kept": plan.kept,
            "replaced": replaced,
            "unread_sheets": unread.iter().map(read_sheets::answered).collect::<Vec<_>>(),
        }))
    }
}

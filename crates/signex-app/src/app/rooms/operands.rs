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
use signex_engine::pcb::rooms::{PlanShape, RoomOptions, SheetMembers, plan_rooms_from_sheets};
use signex_i18n::{Translatable, ids};
use uuid::Uuid;

use super::CreateRoomsMsg;
use crate::app::agent::WaitingCommand;
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::project_sheets::ProjectSheetPlan;
use crate::app::state::commands::place_room::side;
use crate::app::state::commands::{board_rooms, room_answer as answer};
use crate::app::state::queries;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

pub(super) type Ran = (CommandOutcome, Task<Message>);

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
/// step and the command is answered ([`CommandOutcome::Deferred`]). The
/// dialog's Create hands over the sheets it read (`EditReads::room_sheets`)
/// and it runs on them at once.
pub(crate) fn create_rooms_by_operands(app: &mut Signex, args: &CommandArgs) -> Ran {
    let path = match app.named_output_board(args) {
        Ok(path) => path,
        Err(why) => return refused_why(why),
    };
    let request = match rooms_request(args) {
        Ok(request) => request,
        Err(reason) => return refused(reason),
    };
    // The dialog's Create hands over the sheets it read (#2987).
    let given = app.document_state.agent_edits.reads.as_ref();
    if let Some(sheets) = given.and_then(|reads| reads.room_sheets.clone()) {
        let outcome = match app.make_rooms_from_sheets(&path, Ok(sheets), &request) {
            Ok(answer) => CommandOutcome::Answered(answer),
            Err(reason) => CommandOutcome::Disabled { reason },
        };
        return (outcome, Task::none());
    }
    let Some((plan, project_dir, _)) = app.room_sheet_source(&path) else {
        let board = path.file_name().map_or_else(
            || document_of(&path),
            |name| name.to_string_lossy().into_owned(),
        );
        return refused(Translatable::new(ids::ROOMS_BOARD_NO_PROJECT).arg("board", board));
    };
    let command = match AppCommandId::new("create_rooms_from_sheets") {
        Ok(command) => command,
        Err(why) => return refused_why(why),
    };
    let waiting = app.wait_for_command(&command, args);
    let ticket = waiting.ticket;
    let task = read_sheets_for(plan, project_dir, waiting, path, request);
    (CommandOutcome::Deferred { ticket }, task)
}

/// Read the sheets for a command run with operands; it is answered when
/// they land (`CreateRoomsMsg::SheetsReadFor`).
fn read_sheets_for(
    plan: ProjectSheetPlan,
    project_dir: PathBuf,
    waiting: WaitingCommand,
    board: PathBuf,
    request: RoomsRequest,
) -> Task<Message> {
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                super::update::sheet_members(plan, &project_dir)
            })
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
        result: Result<Vec<SheetMembers>, String>,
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
    /// moved and the names kept or replaced.
    fn make_rooms_from_sheets(
        &mut self,
        path: &Path,
        sheets: Result<Vec<SheetMembers>, String>,
        request: &RoomsRequest,
    ) -> Result<serde_json::Value, Translatable> {
        let sheets = match sheets {
            Ok(sheets) if sheets.is_empty() => return Err(Translatable::new(ids::ROOMS_NO_SHEETS)),
            Ok(sheets) => sheets,
            Err(why) => return Err(Translatable::new(ids::ROOMS_READ_FAILED).arg("why", why)),
        };
        let not_open = || Translatable::new(ids::ROOMS_REFUSED).arg("why", "the board is not open");
        let board = self.document_state.pcb_board(path).ok_or_else(not_open)?;
        let mut plan = plan_rooms_from_sheets(board, &sheets, &request.options, &mut app_ids());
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
        }))
    }
}

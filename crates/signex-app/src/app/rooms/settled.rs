//! The read of the Create Rooms from Sheets dialog as work that starts once
//! the project is of one state (#4445). The dialog opens when it landed.
//! `create_rooms_from_sheets` with operands waits in
//! `command/queries/whole_read.rs` instead, which answers its caller.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_i18n::{RenderTranslatable as _, Translatable, ids, t};

use super::state::PendingRooms;
use super::{CreateRoomsDialog, CreateRoomsMsg, read_sheets};
use crate::app::command::queries::{Purpose, ReadHold, SettledWork};
use crate::app::core::room_sheets::RoomSheets;
use crate::app::state::DocumentState;
use crate::app::state::commands::rooms_from_sheets::{not_needed, sheets_for_rooms};
use crate::app::state::reads::{ProjectReads, WholeRead};
use crate::app::{Message, Signex};

/// A read for the dialog on `board`.
struct DialogRead {
    board: PathBuf,
    job: u64,
}

impl DialogRead {
    /// Whether no later read was asked for and its board is still open.
    fn is_wanted(&self, app: &Signex) -> bool {
        app.ui_state.rooms.reads == self.job && app.document_state.pcb_board(&self.board).is_some()
    }
}

/// What rooms on `board` are made from: the project whose sheets
/// [`Signex::room_sheet_source`] gives.
pub(super) fn sheets_read(docs: &DocumentState, board: &Path) -> WholeRead {
    let reads = ProjectReads::SheetsAndBoards;
    match docs.board_project(board, None) {
        Some(project) => WholeRead::of_project(project, reads),
        None => docs.whole_read_of(board, reads),
    }
}

/// Read the sheets of the project of `board`, now or once it is of one state.
pub(super) fn start_dialog_read(app: &mut Signex, board: PathBuf) -> Task<Message> {
    let read = sheets_read(&app.document_state, &board);
    let rooms = &mut app.ui_state.rooms;
    rooms.reads += 1;
    rooms.pending = None;
    let job = rooms.reads;
    app.start_settled(read, Box::new(DialogRead { board, job }))
}

/// The sheets of read `job` came back: open the dialog, or say why not, or
/// read again when they no longer count. Messages names the sheets not read
/// either way.
pub(super) fn land_dialog_read(
    app: &mut Signex,
    job: u64,
    result: Result<RoomSheets, String>,
) -> Task<Message> {
    let rooms = &mut app.ui_state.rooms;
    if job != rooms.reads {
        return Task::none();
    }
    let Some(pending) = rooms.pending.take() else {
        return Task::none();
    };
    let PendingRooms {
        board,
        project_file,
        hold,
    } = *pending;
    if !hold.holds(&app.document_state) {
        return app.start_again_settled(hold, Box::new(DialogRead { board, job }));
    }
    let told = match sheets_for_rooms(result) {
        Ok(RoomSheets { placed, unread }) => {
            let told = not_needed(&unread);
            let mut dialog = CreateRoomsDialog::new(board, project_file, placed);
            dialog.unread = unread;
            dialog.hold = Some(hold);
            rooms.create = Some(Box::new(dialog));
            told
        }
        Err(reason) => Some(reason),
    };
    // Kept whole: it names the sheets not read.
    if let Some(line) = told {
        crate::diagnostics::log_worded_warning(line.render(&app.ui_state.i18n));
    }
    Task::none()
}

/// Why Create may not make rooms of the sheets shown, whose project went to
/// another state since they were read.
pub(super) fn change_refusal(app: &Signex) -> Option<String> {
    let hold = app.ui_state.rooms.create.as_ref()?.hold.as_ref()?;
    let why = hold.change_refusal(&app.document_state)?;
    Some(why.localized(&app.ui_state.i18n).into_string())
}

fn start_read(app: &mut Signex, read: DialogRead, hold: ReadHold) -> Task<Message> {
    let DialogRead { board, job } = read;
    let Some((plan, project_dir, project_file)) = app.room_sheet_source(&board) else {
        let line = t!(app.ui_state.i18n, ids::ROOMS_NO_PROJECT);
        crate::diagnostics::log_warning(line.into_string());
        return Task::none();
    };
    app.ui_state.rooms.pending = Some(Box::new(PendingRooms {
        board,
        project_file,
        hold,
    }));
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                read_sheets::read(&plan, &project_dir, read_sheets::Told::InFull)
            })
            .await
            .unwrap_or_else(|e| Err(format!("the worker stopped: {e}")))
        },
        move |result| Message::from(CreateRoomsMsg::SheetsRead { job, result }),
    )
}

impl SettledWork for DialogRead {
    fn start(self: Box<Self>, app: &mut Signex, hold: ReadHold) -> Task<Message> {
        if !self.is_wanted(app) {
            return Task::none();
        }
        start_read(app, *self, hold)
    }

    fn refused(self: Box<Self>, app: &mut Signex, why: Translatable) -> Task<Message> {
        if self.is_wanted(app) {
            let line = why.localized(&app.ui_state.i18n);
            crate::diagnostics::log_worded_warning(line.into_string());
        }
        Task::none()
    }

    fn purpose(&self) -> Purpose {
        Purpose::Change
    }
}

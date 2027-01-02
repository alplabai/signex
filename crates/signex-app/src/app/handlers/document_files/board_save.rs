//! The app side of a board's save, as `sheet_save.rs` is for a sheet: the
//! core decides the next step (`state/board_save.rs`).

use anyhow::Result;
use iced::Task;

use super::save_port::{SheetSave, StoreSave, no_store};
use super::save_step::{carry_out, left_folders};
use crate::app::engine_ids::app_ids;
use crate::app::state::{BoardSaveAnswers, BoardSaveWrite, SaveRequest, SaveStep, StoreAnswers};
use crate::app::{Message, Signex};

/// Save a board, or the copy a Save As of one makes, as `request` asks.
/// `Ok(None)` when there is nothing to write.
pub(crate) fn begin_board_save(
    app: &mut Signex,
    request: SaveRequest,
) -> Result<Option<Task<Message>>> {
    let target = request.target.clone();
    let step = plan_board_save(app, request)?;
    if matches!(step, SaveStep::NothingToWrite) {
        return Ok(None);
    }
    carry_out(app, &target, step, write_board).map(Some)
}

/// Write the copy a Save As of a board makes.
pub(crate) fn begin_board_save_as(app: &mut Signex, request: SaveRequest) -> Result<Task<Message>> {
    let begun = begin_board_save(app, request)?;
    Ok(begun.unwrap_or_else(Task::none))
}

/// The core's next step of `request`, its questions answered: the folders a
/// rename left on the disk, the store and the running binds.
fn plan_board_save(app: &mut Signex, request: SaveRequest) -> Result<SaveStep<BoardSaveWrite>> {
    let left = left_folders(app, &request);
    let binds = &app.agent.journal_binds_running;
    let answers = BoardSaveAnswers {
        store: StoreAnswers {
            has_store: app.effect_ports.is_some(),
            is_binding: &|project| binds.contains(&project),
        },
        left,
        ids: &mut app_ids(),
    };
    app.document_state.plan_board_save(request, answers)
}

fn write_board(app: &mut Signex, write: BoardSaveWrite) -> Result<Task<Message>> {
    let ports = app.effect_ports.clone().ok_or_else(no_store)?;
    let BoardSaveWrite {
        save,
        target,
        save_as_from,
        bytes,
        revision,
        expect,
        recorded,
    } = write;
    let board = SheetSave {
        target,
        save_as_from,
        bytes,
        // A board has no pictures to copy, so nothing is re-encoded.
        reencode: None,
        revision,
        expect,
        recorded,
    };
    Ok(app.begin_store_write(StoreSave::new(ports, save), board))
}

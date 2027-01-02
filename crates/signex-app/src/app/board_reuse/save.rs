//! The end of a reuse block's save (#2410): its file written through the
//! document store, and the command that asked for it answered when the write
//! ended, as `save_snippet` is (`design_reuse/snippets.rs`). Every save that
//! waits is answered once: written, refused, dropped or replaced.

use std::path::Path;

use iced::Task;
use serde_json::{Value, json};
use signex_i18n::{Translatable, ids};

use super::store::{self, BlockRefusal, BlockWrite};
use super::{ReuseBlockMsg, SavedBlock};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::document_files::store_create::{CreatePlace, Creation};
use crate::app::{Message, PcbMsg, Signex};
use crate::keymap::AppCommandId;

/// Keep the save run with `args` waiting for its block's file: the ticket it
/// is answered on.
pub(super) fn wait_for_write(
    app: &mut Signex,
    board: &Path,
    args: &CommandArgs,
) -> Result<u64, String> {
    let command = AppCommandId::new("save_board_reuse_block")?;
    let waiting = app.wait_for_command(&command, args);
    let ticket = waiting.ticket;
    let save = (board.to_path_buf(), waiting);
    app.agent.block_saves.insert(ticket, save);
    Ok(ticket)
}

/// What a save of `board` answers.
pub(super) fn answer(saved: &SavedBlock, board: &Path) -> Value {
    let mut answer = serde_json::to_value(saved).unwrap_or_else(|_| json!({}));
    answer["document"] = json!(board.display().to_string());
    answer
}

/// The save of `saved` ended: say it in Messages, and answer the command that
/// waits on `ticket`.
pub(super) fn save_ended(
    app: &mut Signex,
    saved: &SavedBlock,
    result: Result<(), BlockRefusal>,
    ticket: Option<u64>,
) -> Task<Message> {
    let said = result.as_ref().copied().map_err(|not| not.said.clone());
    app.report_block_written(saved, said);
    let Some((board, waiting)) = ticket.and_then(|t| app.agent.block_saves.remove(&t)) else {
        return Task::none();
    };
    match result {
        Ok(()) => {
            let answer = answer(saved, &board);
            app.finish_written_command(waiting, &board, move |_| CommandOutcome::Answered(answer))
        }
        Err(not) => {
            let reason = Translatable::new(ids::PCB_REUSE_BLOCK_NOT_WRITTEN)
                .arg("name", saved.name.as_str())
                .arg("file", saved.file.display().to_string())
                .arg("why", not.why);
            app.finish_completed_command(waiting, &board, move |_| CommandOutcome::Disabled {
                reason,
            })
        }
    }
}

/// The save waiting on `ticket` was not written: a later save of the block
/// `name` took its place.
pub(super) fn save_replaced(app: &mut Signex, name: &str, ticket: u64) -> Task<Message> {
    let Some((board, waiting)) = app.agent.block_saves.remove(&ticket) else {
        return Task::none();
    };
    let reason = Translatable::new(ids::PCB_REUSE_BLOCK_REPLACED).arg("name", name);
    app.finish_completed_command(waiting, &board, move |_| CommandOutcome::Disabled {
        reason,
    })
}

/// Write a saved block's file through the document store, off the update
/// thread. One file's writes are started one at a time
/// ([`super::ReuseBlockStore::begin_write`]). A project closed meanwhile has
/// no folder to write in any more, so the save ends there.
pub(super) fn write_block_task(
    app: &mut Signex,
    (saved, text, asked_by, ticket): BlockWrite,
) -> Task<Message> {
    let folder = store::project_folder(&saved.file).to_path_buf();
    let docs = &app.document_state;
    let known = docs.reuse_blocks.is_on_disk(&folder, &saved.name);
    let project = (docs.projects.iter()).find(|p| p.path.parent() == Some(folder.as_path()));
    let file = saved.file.clone();
    let ended = move |result| {
        Message::Pcb(PcbMsg::ReuseBlock(ReuseBlockMsg::Written {
            saved,
            result,
            ticket,
        }))
    };
    let Some(project) = project else {
        let why = "its project is not open any more".to_string();
        return Task::done(ended(Err(why.into())));
    };
    let place = CreatePlace {
        project: Some(project.id),
        beside: project.path.clone(),
        folder,
        file: file.clone(),
    };
    Creation::new(
        place,
        asked_by,
        move |files| store::write_block(files, &file, &text, known),
        move |result| ended(result.unwrap_or_else(|failed| Err(failed.why.into()))),
    )
    .begin(app)
}

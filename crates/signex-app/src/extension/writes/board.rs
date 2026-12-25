//! Engine commands an extension submits to one open board (#4045): one undo
//! step through `Signex::execute_board_commands` with a `CheckedStep`, so
//! the document lease, the read-only state and the revision are checked as
//! for the app's own board edits.

use std::path::PathBuf;

use iced::Task;
use signex_engine::pcb::BoardCommand;
use signex_types::document_id::DocumentId;

use super::{Asker, BoardCommandsApplied, BoardCommandsRequest, WriteRefused};
use crate::app::document_ids::DocumentTarget;
use crate::app::{CheckedStep, DocumentKey, Message, Signex};
use crate::keymap::permission::PermissionClass;

/// Run `request` and answer the extension with the new revision or the
/// refusal.
pub(super) fn submit(
    app: &mut Signex,
    asker: &Asker,
    request: BoardCommandsRequest,
) -> Task<Message> {
    let BoardCommandsRequest {
        document,
        commands,
        label,
        expected_revision,
    } = request;
    let step = CheckedStep {
        label: &label,
        expected_revision,
    };
    let result = apply(app, asker, document, commands, step);
    asker.reply(BoardCommandsApplied {
        document,
        label,
        result,
    })
}

fn apply(
    app: &mut Signex,
    asker: &Asker,
    document: DocumentId,
    commands: Vec<BoardCommand>,
    step: CheckedStep<'_>,
) -> Result<u64, WriteRefused> {
    asker.permits(PermissionClass::Edit)?;
    let path = open_board(app, document)?;
    // A whole board put in place skips the engine's own checks.
    if (commands.iter()).any(|command| matches!(command, BoardCommand::ReplaceBoard { .. })) {
        return Err(WriteRefused::Refused(format!(
            "{}: a command that replaces the whole board is not taken from an extension",
            path.display()
        )));
    }
    app.execute_board_commands(&path, commands, Some(step))
        .map_err(WriteRefused::Board)?;
    let engine = app.document_state.board_engine(&path);
    engine
        .map(signex_engine::pcb::BoardEngine::revision)
        .ok_or_else(|| WriteRefused::Refused(format!("{} closed", path.display())))
}

/// The path of the open board `document`. A sheet is refused: its edits are
/// a different command set, not taken from an extension yet.
fn open_board(app: &Signex, document: DocumentId) -> Result<PathBuf, WriteRefused> {
    let entries = app.all_document_entries();
    let entry = app.entry_named(entries, &DocumentTarget::Id(document));
    match entry.and_then(|entry| entry.key) {
        Some(DocumentKey::Pcb(path)) => Ok(path),
        Some(_) => Err(WriteRefused::Refused(format!(
            "document {document} is not a board; only boards take engine commands from an extension"
        ))),
        None => Err(WriteRefused::Refused(format!(
            "no open document has the id {document}"
        ))),
    }
}

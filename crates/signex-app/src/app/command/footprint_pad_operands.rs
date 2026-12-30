//! The open footprint a command names, and the message that edits it as the
//! editor's own dialogs do: `footprint_sketch_move`, and the run of the
//! footprint plans (`footprint_move_pads`, `footprint_align_pads`; #3013).

use std::path::{Path, PathBuf};

use iced::Task;

use super::CommandArgs;
use super::document_operands::named;
use crate::app::state::commands::footprint_of;
use crate::app::{Message, Signex};
use crate::library::messages::{FootprintEditorMsg, LibraryMessage, PrimitiveEdit};

/// The path of the open footprint `document` names.
pub(super) fn named_footprint(app: &Signex, args: &CommandArgs) -> Result<PathBuf, String> {
    footprint_of(&named(app, args)?)
}

/// Send `msg` to the footprint editor at `path`, as the dialog's button does.
pub(super) fn send(app: &mut Signex, path: &Path, msg: FootprintEditorMsg) -> Task<Message> {
    app.update(Message::Library(LibraryMessage::PrimitiveEditorEvent {
        path: path.to_path_buf(),
        msg: PrimitiveEdit::Footprint(msg),
    }))
}

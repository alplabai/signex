//! The message that edits an open footprint as the editor's own dialogs do,
//! for the run of the footprint plans: `footprint_sketch_move`,
//! `footprint_move_pads` and `footprint_align_pads` (#3013).

use std::path::Path;

use iced::Task;

use crate::app::{Message, Signex};
use crate::library::messages::{FootprintEditorMsg, LibraryMessage, PrimitiveEdit};

/// Send `msg` to the footprint editor at `path`, as the dialog's button does.
pub(super) fn send(app: &mut Signex, path: &Path, msg: FootprintEditorMsg) -> Task<Message> {
    app.update(Message::Library(LibraryMessage::PrimitiveEditorEvent {
        path: path.to_path_buf(),
        msg: PrimitiveEdit::Footprint(msg),
    }))
}

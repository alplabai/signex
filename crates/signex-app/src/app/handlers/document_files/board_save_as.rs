//! A board saved at a place the person picked, offered by the card of a save
//! its own folder refused (#4025). The open board follows the new file, as a
//! sheet does after Save As; the old file stays as it is.

use iced::Task;

use crate::app::state::document_kinds::LandedSaveAs;
use crate::app::{Message, Signex};

/// The copy of a board landed. A board has no pictures to follow it.
pub(crate) fn apply_board_saved_as(app: &mut Signex, copy: LandedSaveAs<'_>) -> Task<Message> {
    let LandedSaveAs { from, to, .. } = copy;
    let Some(copied) = (app.document_state).board_copy_written(from, to, copy.revision) else {
        app.report_save_failure(
            "Failed to save active document as",
            &anyhow::anyhow!(
                "the copy was written to {}, but the board was closed or that file was opened \
                 meanwhile, so nothing follows the copy",
                to.display()
            ),
        );
        return Task::none();
    };
    app.rekey_to_recorded(from, to);
    let id = signex_types::format::document_id_in_header("snxpcb", &copy.saved.bytes);
    app.document_state.board_saved_as(to, id, copied.holds_all);
    crate::diagnostics::log_info(format!("[save-as] Wrote {}", to.display()));
    Task::none()
}

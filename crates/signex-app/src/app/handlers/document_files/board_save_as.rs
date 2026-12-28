//! A board saved at a place the person picked, offered by the card of a save
//! its own folder refused (#4025). The open board follows the new file, as a
//! sheet does after Save As; the old file stays as it is.

use std::path::Path;

use crate::app::Signex;
use crate::app::state::CommitBytes;

/// The copy of the board at `from` landed at `to`, holding the board as it
/// was at `revision`.
pub(super) fn apply_board_saved_as(
    app: &mut Signex,
    from: &Path,
    to: &Path,
    revision: u64,
    saved: &CommitBytes,
) {
    let docs = &app.document_state;
    if !docs.holds_pcb(from) || docs.pcb_path_clash(from, to) {
        app.report_save_failure(
            "Failed to save active document as",
            &anyhow::anyhow!(
                "the copy was written to {}, but the board was closed or that file was opened \
                 meanwhile, so nothing follows the copy",
                to.display()
            ),
        );
        return;
    }
    // Glyphs worked out since (#4383) are derived data: the copy still
    // holds what the board holds.
    let is_current = docs.pcb_revisions.get(from).copied().unwrap_or(0) == revision
        || (docs.board_engine(from)).is_some_and(|engine| engine.is_content_at(revision));
    // The records of the old file go first, so that they do not replace
    // those the write just made for the new one.
    app.document_state.board_leaves_file(from);
    app.rekey_to_recorded(from, to);
    let id = signex_types::format::document_id_in_header("snxpcb", &saved.bytes);
    app.document_state.board_saved_as(to, id, is_current);
    crate::diagnostics::log_info(format!("[save-as] Wrote {}", to.display()));
}

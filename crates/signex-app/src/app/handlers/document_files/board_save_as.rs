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
    let is_current = docs.pcb_revisions.get(from).copied().unwrap_or(0) == revision;
    // The records of the old file go first, so that they do not replace
    // those the write just made for the new one.
    app.document_state.document_saves.forget_disk_records(from);
    app.record_real_path_of(to);
    app.rekey_document(from, to);
    let docs = &mut app.document_state;
    docs.document_saves.clear_failure(from);
    docs.document_saves.clear_failure(to);
    // The copy was written with an id of its own (#2172).
    let id = signex_types::format::document_id_in_header("snxpcb", &saved.bytes);
    if let (Some(id), Some(engine)) = (id, docs.board_engine_mut(to)) {
        engine.reassign_document_id(id.as_uuid());
    }
    if is_current {
        docs.mark_document_clean(to);
    } else {
        // Edited during the write: the file holds an older board.
        docs.forget_board_save_point(to);
        docs.mark_document_dirty(to);
    }
    crate::diagnostics::log_info(format!("[save-as] Wrote {}", to.display()));
}

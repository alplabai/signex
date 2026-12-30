//! Which commands write a typed timing Source draft first (#3522 W5). The
//! timing diagram commands themselves are planned in the core
//! (`state/commands/timing_diagrams.rs`).

use std::path::Path;

use crate::app::Signex;
use crate::extension::EditKind;
use crate::keymap::AppCommandId;

/// Whether `command` leaves the typed text on `sheet` as it is: a timing
/// diagram command on a sheet that takes no edits is refused before the text
/// is touched. Text tried on such a sheet waits as refused, and a deselect
/// no longer writes it.
pub(super) fn leaves_timing_drafts(app: &Signex, command: &AppCommandId, sheet: &Path) -> bool {
    matches!(
        command.as_str(),
        "place_timing_diagram" | "set_timing_diagram"
    ) && (app.document_state.sheet_read_only_at(sheet).is_some()
        || app.lease_refusal_line(sheet, EditKind::Edit).is_some())
}

/// Whether `command` first writes the person's typed timing source on the
/// sheet it acts on, as its own undo step: the operand edits of timing
/// diagrams, a delete by ids and an agent's save (#3522). The edit then
/// applies over the typed text instead of being overwritten by it later.
/// `apply_edits` lands every sheet's drafts itself, after its revision
/// checks (`agent_edits::apply`, #3577).
pub(super) fn lands_timing_drafts_first(command: &AppCommandId) -> bool {
    matches!(
        command.as_str(),
        "place_timing_diagram" | "set_timing_diagram" | "delete_selection" | "save_document"
    )
}

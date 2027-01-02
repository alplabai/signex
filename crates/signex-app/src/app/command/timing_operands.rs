//! Which commands leave a typed timing Source draft as it is (#3522 W5);
//! which write it first says `state/typed_sheet_values.rs`. The timing
//! diagram commands themselves are planned in the core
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

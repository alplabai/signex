//! The projects a symbol Delete looks through for uses of the symbol (#4445).
//! The open sheets come from memory and the closed ones from disk, so the
//! answer counts only while each of those projects is of the state it was in
//! when the Delete was pressed. Otherwise nothing is known about the uses in
//! that project, and the Delete is refused: the warning goes too, since its
//! "Delete anyway" would answer for a list that is out of date.

use signex_i18n::{RenderTranslatable as _, Translatable, ids};

use crate::app::Signex;
use crate::app::command::queries::ReadHold;
use crate::app::state::DocumentState;
use crate::app::state::sheet_refs::file_label;

/// The state now of every project with sheets and every open sheet of none.
pub(super) fn taken_now(docs: &DocumentState) -> Vec<ReadHold> {
    let reads = docs.sheets_of_everything().into_iter();
    reads.map(|read| ReadHold::now(docs, read)).collect()
}

/// Refuse the Delete of the symbol `name` when one of `holds` does not count.
/// The refusal names that project; returns whether it was refused.
pub(super) fn refuse_changed(app: &Signex, holds: &[ReadHold], name: &str) -> bool {
    let docs = &app.document_state;
    let changed = holds.iter().find_map(|hold| {
        let reason = hold.change_refusal(docs)?;
        Some((file_label(hold.file()), reason))
    });
    let Some((project, reason)) = changed else {
        return false;
    };
    let why = Translatable::new(ids::LIBRARY_SYMBOL_DELETE_NOT_KNOWN)
        .arg("name", name.to_string())
        .arg("project", project)
        .arg("reason", reason.render_en_us());
    crate::diagnostics::log_worded_warning(why.render_en_us());
    true
}

/// Take back the Delete that waits for its check or its answer when a project
/// changed since it was pressed; returns whether it was.
pub(super) fn refuse_pending(app: &mut Signex) -> bool {
    let Some(pending) = app.library.pending_symbol_delete.as_ref() else {
        return false;
    };
    if !refuse_changed(app, &pending.holds, &pending.warning.name) {
        return false;
    }
    app.library.pending_symbol_delete = None;
    app.refresh_panel_ctx();
    true
}

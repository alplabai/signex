//! Whether an edit that names its part by the parts read may be made now.
//! The link of the row shown says which part is meant, so an ordinary sheet
//! change refuses nothing; a list from before a branch switch that changed
//! files does. A typed value is stored only on the part it was typed for. A
//! refusal is shown under the variant list and changes nothing.

use iced::Task;
use signex_i18n::{Translatable, ids};
use signex_types::pcb::SymbolLink;

use super::manager::{OverrideDraft, VariantCell};
use super::unread::refused_behind_switch;
use super::{parts_read_holds, read_failed};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

/// Whether an edit of the variants' parts is refused: behind a branch
/// switch, or without a parts list read since the last one that changed
/// files. The caller then returns [`read_after_part_edit`].
pub(super) fn refused_to_edit_parts(app: &mut Signex, project_id: ProjectId) -> bool {
    if refused_behind_switch(app, project_id) {
        return true;
    }
    let why = no_usable_parts(app, project_id);
    say_refused(app, project_id, why)
}

/// Whether the value `draft`, typed for `cell`, is refused: as any part
/// edit, or because another part or none has the cell's designator now. One
/// refused before also waits for a read of the sheets as they are. The draft
/// kept is marked as refused.
pub(super) fn refused_to_store(
    app: &mut Signex,
    project_id: ProjectId,
    cell: &VariantCell,
    draft: &OverrideDraft,
) -> bool {
    let is_refused = refused_to_edit_parts(app, project_id) || {
        let why = if draft.was_refused && !holds(app, project_id) {
            Some(Translatable::new(ids::COMMAND_NEEDS_EDIT_STILL_CHANGING))
        } else {
            not_its_part(app, project_id, cell, draft)
        };
        say_refused(app, project_id, why)
    };
    if is_refused
        && let Some(tab) = app.document_view.project_tabs.get_mut(&project_id)
        && let Some(kept) = tab.variant_manager.draft.as_mut()
    {
        kept.was_refused = true;
    }
    is_refused
}

/// Reads the parts again after a part edit, done or refused, unless a read
/// runs or the list kept holds.
pub(super) fn read_after_part_edit(app: &mut Signex, project_id: ProjectId) -> Task<Message> {
    let is_reading = (app.document_view.project_tabs.get(&project_id))
        .is_some_and(|tab| tab.variant_parts_reading);
    if is_reading {
        Task::none()
    } else {
        app.read_variant_parts(project_id, false)
    }
}

/// Shows `why`, if the edit is refused; whether it is.
fn say_refused(app: &mut Signex, project_id: ProjectId, why: Option<Translatable>) -> bool {
    let is_refused = why.is_some();
    if is_refused && let Some(tab) = app.document_view.project_tabs.get_mut(&project_id) {
        tab.variant_problem = None;
        tab.variant_unread_refused = None;
        tab.variant_edit_refused = why;
    }
    is_refused
}

/// Whether the list kept was read from the sheets as they are.
fn holds(app: &Signex, project_id: ProjectId) -> bool {
    let project = app.document_state.project_by_id(project_id);
    let tab = app.document_view.project_tabs.get(&project_id);
    project.zip(tab).is_some_and(|(project, tab)| {
        parts_read_holds(tab, project, app.document_state.sheet_content_epoch)
    })
}

/// Why the list kept cannot name a part: it is from before a branch switch
/// that changed files, or there is none, and the edit would carry a bare
/// designator. `None` for a closed project, which the edit itself refuses.
fn no_usable_parts(app: &Signex, project_id: ProjectId) -> Option<Translatable> {
    app.document_state.project_by_id(project_id)?;
    let tab = app.document_view.project_tabs.get(&project_id)?;
    let has_these_files = (app.document_state).has_sheet_files_of(tab.variant_parts_epoch);
    match tab.variant_parts.as_deref() {
        Some(Ok(_)) if has_these_files => None,
        Some(Err(why)) if has_these_files => {
            let why = read_failed(&app.ui_state.i18n, why).to_string();
            Some(Translatable::new(ids::COMMAND_NEEDS_EDIT_NOT_READ).arg("why", why))
        }
        _ => Some(Translatable::new(ids::COMMAND_NEEDS_EDIT_STILL_CHANGING)),
    }
}

fn not_its_part(
    app: &Signex,
    project_id: ProjectId,
    cell: &VariantCell,
    draft: &OverrideDraft,
) -> Option<Translatable> {
    let matrix = app.variant_read(project_id)?;
    let row = (matrix.rows.iter()).find(|row| row.designator == cell.designator);
    let why = match row {
        None => ids::VARIANT_VALUE_PART_GONE,
        Some(row) if is_same_part(draft.part.as_ref(), row.link.as_ref()) => return None,
        Some(_) => ids::VARIANT_VALUE_PART_REPLACED,
    };
    Some(Translatable::new(why).arg("designator", cell.designator.as_str()))
}

/// Whether the part typed for is the one read now. Parts without a link are
/// known by their designator only, which the caller matched.
fn is_same_part(typed_for: Option<&SymbolLink>, now: Option<&SymbolLink>) -> bool {
    match (typed_for, now) {
        (Some(typed_for), Some(now)) => typed_for.names_part(&now.sheet, &now.units),
        (None, None) => true,
        _ => false,
    }
}

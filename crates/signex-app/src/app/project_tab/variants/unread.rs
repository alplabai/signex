//! Sheets the Variant Manager's parts read reached and could not take
//! (#4221): damaged, missing, saved by a newer version, or placed from
//! outside their folder. Their parts are not in the matrix, so an edit of
//! the whole parts list (Duplicate, an edit of every channel) is refused
//! while any is, in the window and as a command, naming them. An edit of
//! one part the read lists stays allowed.

use signex_i18n::{I18n, Localized, Translatable, ids, t};

use super::{UnreadEdit, WholeReadError, read_failed};
use crate::app::Signex;
use crate::app::state::ProjectId;

/// Whether the project's last parts read left sheets unread; if so `edit`
/// is refused and the refusal shown under the variant list. Nothing is
/// changed either way. The caller starts a new read on a refusal, so a
/// sheet repaired on disk since is taken by the next try.
pub(super) fn refused_for_unread(
    app: &mut Signex,
    project_id: ProjectId,
    edit: UnreadEdit,
) -> bool {
    let Some(tab) = app.document_view.project_tabs.get_mut(&project_id) else {
        return false;
    };
    if tab.variant_parts_unread.is_empty() {
        return false;
    }
    tab.variant_unread_refused = Some(edit);
    true
}

/// Whether an edit of the variants' parts is refused because the project is
/// not of one state after a branch switch, as the commands of the same edits
/// are; the reason is shown under the variant list, in place of an earlier
/// one. Nothing is changed.
pub(super) fn refused_behind_switch(app: &mut Signex, project_id: ProjectId) -> bool {
    let refused = (app.document_state).refuse_unsettled_edit(project_id).err();
    let is_refused = refused.is_some();
    if let Some(tab) = app.document_view.project_tabs.get_mut(&project_id) {
        if is_refused {
            tab.variant_problem = None;
            tab.variant_unread_refused = None;
        }
        tab.variant_edit_refused = refused;
    }
    is_refused
}

/// One unread sheet and why, as the lists name it.
fn sheet_words(i18n: &I18n, why: &WholeReadError) -> String {
    match why {
        WholeReadError::Parts(why) => read_failed(i18n, why).to_string(),
        WholeReadError::SheetUnreadable { path, why } => t!(
            i18n,
            ids::VARIANT_SHEET_UNREADABLE,
            "path" => path.display().to_string(),
            "why" => why.as_str()
        )
        .to_string(),
        WholeReadError::SheetMissing(path) => t!(
            i18n,
            ids::VARIANT_SHEET_MISSING,
            "path" => path.display().to_string()
        )
        .to_string(),
        WholeReadError::ReferenceRefused { parent, reference } => t!(
            i18n,
            ids::VARIANT_SHEET_REFUSED,
            "parent" => parent.display().to_string(),
            "reference" => reference.as_str()
        )
        .to_string(),
    }
}

/// Why a command found no parts at all: no root sheet, or `why` it was not
/// read.
pub(crate) fn no_parts_words(i18n: &I18n, why: &WholeReadError) -> String {
    match why {
        WholeReadError::Parts(why) => read_failed(i18n, why).to_string(),
        WholeReadError::SheetUnreadable { .. }
        | WholeReadError::SheetMissing(_)
        | WholeReadError::ReferenceRefused { .. } => {
            let reason = sheet_words(i18n, why);
            t!(i18n, ids::PROJECT_VARIANTS_READ_FAILED, "reason" => reason).to_string()
        }
    }
}

/// Every unread sheet, joined.
fn sheets_words(i18n: &I18n, unread: &[WholeReadError]) -> String {
    let words: Vec<String> = unread.iter().map(|why| sheet_words(i18n, why)).collect();
    words.join("; ")
}

/// Why `edit` is refused, for the window; `None` when every sheet read.
pub(crate) fn refusal_words(
    i18n: &I18n,
    edit: UnreadEdit,
    unread: &[WholeReadError],
) -> Option<Localized> {
    (!unread.is_empty()).then(|| {
        t!(
            i18n,
            ids::VARIANT_SHEETS_UNREAD,
            "edit" => edit.token(),
            "count" => unread.len(),
            "sheets" => sheets_words(i18n, unread)
        )
    })
}

/// Why `edit` is refused, as a command's answer (the catalog's English
/// names the sheets).
pub(crate) fn refusal(edit: UnreadEdit, unread: &[WholeReadError]) -> Translatable {
    Translatable::new(ids::VARIANT_SHEETS_UNREAD)
        .arg("edit", edit.token())
        .arg("count", unread.len())
        .arg("sheets", sheets_words(&I18n::en_us(), unread))
}

/// Why the edit of the part `designator`, which is on no sheet that was
/// read, is refused as a command.
pub(crate) fn part_not_found(designator: String, unread: &[WholeReadError]) -> Translatable {
    Translatable::new(ids::VARIANT_COMMAND_PART_NOT_FOUND)
        .arg("designator", designator)
        .arg("count", unread.len())
        .arg("sheets", sheets_words(&I18n::en_us(), unread))
}

/// The lines under the variant list (#4221): the whole-list edit last
/// refused, then the sheets whose parts are not listed. None when every
/// sheet read.
pub(super) fn unread_lines(tab: &super::super::ProjectTabState, i18n: &I18n) -> Vec<Localized> {
    let unread = tab.variant_parts_unread.as_slice();
    let refused = (tab.variant_unread_refused).and_then(|edit| refusal_words(i18n, edit, unread));
    refused
        .into_iter()
        .chain(listed_words(i18n, unread))
        .collect()
}

/// The Variant Manager's line naming the sheets whose parts are not
/// listed; `None` when every sheet read.
pub(crate) fn listed_words(i18n: &I18n, unread: &[WholeReadError]) -> Option<Localized> {
    (!unread.is_empty()).then(|| {
        t!(
            i18n,
            ids::VARIANT_SHEETS_UNREAD_LISTED,
            "count" => unread.len(),
            "sheets" => sheets_words(i18n, unread)
        )
    })
}

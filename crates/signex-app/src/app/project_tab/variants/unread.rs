//! Sheets the Variant Manager's parts read reached and could not take
//! (#4221): damaged, missing, saved by a newer version, or placed from
//! outside their folder. Their parts are not in the matrix, so an edit of
//! the whole parts list (Duplicate, an edit of every channel) is refused
//! while any is, in the window and as a command, naming them. An edit of
//! one part the read lists stays allowed.

use signex_i18n::{I18n, Localized, Translatable, ids, t};

use super::{WholeReadError, read_failed};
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

/// An edit that needs the parts of every sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnreadEdit {
    /// Duplicate variant: the copy takes each part's sheet fit.
    Duplicate,
    /// Fit, alternate or value for every channel's copy of a part.
    Channels,
}

impl UnreadEdit {
    /// The message's selector for the edit.
    fn token(self) -> &'static str {
        match self {
            UnreadEdit::Duplicate => "duplicate",
            UnreadEdit::Channels => "channels",
        }
    }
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
/// names the sheets); `None` when every sheet read.
pub(crate) fn refusal(edit: UnreadEdit, unread: &[WholeReadError]) -> Option<Translatable> {
    (!unread.is_empty()).then(|| {
        Translatable::new(ids::VARIANT_SHEETS_UNREAD)
            .arg("edit", edit.token())
            .arg("count", unread.len())
            .arg("sheets", sheets_words(&I18n::en_us(), unread))
    })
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

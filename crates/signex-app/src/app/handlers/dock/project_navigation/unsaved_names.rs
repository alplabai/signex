//! The documents with unsaved edits, as the Remove dialog names them: in the
//! Exclude prompt, and in the Delete card before anything is deleted. Both
//! are read from the Model on every draw, so a document that becomes unsaved
//! while the dialog is open is named too.

use std::path::PathBuf;

use super::remove_library_scope::unsaved_in_library;
use crate::app::state::scope::{path_is_under, path_key_with};
use crate::app::state::sheet_refs::file_label;
use crate::app::{RemoveDialogState, Signex};

/// How many names are listed before "and N more".
const NAMES_SHOWN: usize = 3;

/// A list of names, cut to a length a dialog has room for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UnsavedNames {
    pub(crate) count: usize,
    /// The first [`NAMES_SHOWN`], comma separated.
    pub(crate) shown: String,
    /// How many are not in `shown`.
    pub(crate) more: usize,
}

impl UnsavedNames {
    /// `None` when there is nothing to name.
    fn of(names: &[String]) -> Option<Self> {
        let listed = names.len().min(NAMES_SHOWN);
        (!names.is_empty()).then(|| Self {
            count: names.len(),
            shown: names[..listed].join(", "),
            more: names.len() - listed,
        })
    }

    pub(super) fn of_documents(docs: &[PathBuf]) -> Option<Self> {
        let names: Vec<String> = docs.iter().map(|doc| file_label(doc)).collect();
        Self::of(&names)
    }
}

/// The documents whose unsaved edits a Delete of `state` loses: what the
/// Exclude prompt counts, typed text included, and the sheets it does not see
/// yet. Those have a typed timing source, which either confirm puts on the
/// sheet first, or a drawing value still being typed, whether or not it reads
/// as a number. Of other typed text, what no save would keep is not counted.
pub(crate) fn lost_by_delete(app: &Signex, state: &RemoveDialogState) -> Option<UnsavedNames> {
    let fold = app.dialog_fold(state);
    let mut docs = app.unsaved_documents(&state.target_path, fold);
    let live = app.document_view.live_drawing_edit.iter();
    let typed = (app.timing_draft_sheets().into_iter()).chain(live.map(|edit| edit.path.clone()));
    for sheet in typed {
        let key = path_key_with(&sheet, fold);
        if path_is_under(&sheet, &state.target_path, fold)
            && docs.iter().all(|doc| path_key_with(doc, fold) != key)
        {
            docs.push(sheet);
        }
    }
    docs.sort();
    UnsavedNames::of_documents(&docs)
}

/// The unsaved edits a Delete of the library `state` is refused over
/// ([`unsaved_in_library`]): nothing of them is lost.
pub(crate) fn blocking_library_delete(
    app: &Signex,
    state: &RemoveDialogState,
) -> Option<UnsavedNames> {
    let fold = app.dialog_fold(state);
    UnsavedNames::of(&unsaved_in_library(app, &state.target_path, fold))
}

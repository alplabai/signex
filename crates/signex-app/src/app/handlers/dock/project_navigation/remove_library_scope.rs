//! What a library delete must wait for, and what it takes with it.
//!
//! Deleting `<dir>/<name>.snxlib` also clears the library's known folders
//! (`library_delete`), so a draft living there, a write still running or a
//! mount still preparing would be lost or recreate files after the delete.

use super::*;
use crate::app::library_delete::known_folders;
use crate::app::state::scope::{CaseFold, path_is_under};

impl Signex {
    /// The known library folders beside the manifest `target`; empty for any
    /// other target.
    pub(super) fn library_folder_roots(target: &std::path::Path) -> Vec<std::path::PathBuf> {
        library_folder_roots(target)
    }

    /// Why deleting the library `target` must wait, or `None`.
    pub(super) fn library_delete_refusal(
        &self,
        target: &std::path::Path,
        fold: CaseFold,
    ) -> Option<String> {
        library_delete_refusal(self, target, fold)
    }

    /// Editors holding unsaved edits for the library `target`, compared by
    /// the same case policy as the drafts beside them.
    fn dirty_editors_under(
        &self,
        target: &std::path::Path,
        fold: CaseFold,
    ) -> Vec<crate::library::state::EditorAddress> {
        dirty_editors_under(self, target, fold)
    }

    /// Say in Messages which unsaved editors closing the finished delete of
    /// `target` drops: one may have gone dirty while the worker ran.
    /// `deleted` is false when the file was already gone and this app removed
    /// nothing; the editors are dropped all the same.
    pub(super) fn report_editors_lost_to_delete(
        &self,
        target: &std::path::Path,
        fold: CaseFold,
        deleted: bool,
    ) {
        report_editors_lost_to_delete(self, target, fold, deleted)
    }

    /// The library was deleted from `dir`: close the tabs and drop the
    /// documents of the files its clean-up removed. What is in `left` stays.
    pub(super) fn forget_deleted_library_folders(
        &mut self,
        dir: &std::path::Path,
        left: &[std::path::PathBuf],
        fold: CaseFold,
    ) -> Vec<iced::Task<Message>> {
        forget_deleted_library_folders(self, dir, left, fold)
    }
}

fn library_folder_roots(target: &std::path::Path) -> Vec<std::path::PathBuf> {
    if !crate::app::file_extension::has_extension(target, "snxlib") {
        return Vec::new();
    }
    let Some(dir) = target.parent() else {
        return Vec::new();
    };
    known_folders()
        .into_iter()
        .map(|(folder, _)| dir.join(folder))
        .collect()
}

fn library_delete_refusal(
    app: &Signex,
    target: &std::path::Path,
    fold: CaseFold,
) -> Option<String> {
    if !crate::app::file_extension::has_extension(target, "snxlib") {
        return None;
    }
    if app
        .library
        .pending_mounts
        .keys()
        .any(|p| path_is_under(p, target, fold))
    {
        return Some("This library is still opening. Try again in a moment.".to_string());
    }
    if let Some(editor) = app.dirty_editors_under(target, fold).first() {
        return Some(format!(
            "Deleting the library would discard unsaved edits to {}. Save or close it first.",
            crate::library::state::editor_label(&app.document_state.row_drafts, editor)
        ));
    }
    let dirty = Signex::library_folder_roots(target)
        .iter()
        .flat_map(|root| app.unsaved_documents(root, fold))
        .next()?;
    Some(format!(
        "Deleting the library would discard unsaved changes to {}. Save or close it first.",
        dirty.display()
    ))
}

/// The names of the unsaved edits [`library_delete_refusal`] refuses over:
/// the component rows of the library `target`, then the documents in its
/// folders. Empty for any other target.
pub(super) fn unsaved_in_library(
    app: &Signex,
    target: &std::path::Path,
    fold: CaseFold,
) -> Vec<String> {
    if !crate::app::file_extension::has_extension(target, "snxlib") {
        return Vec::new();
    }
    let rows = &app.document_state.row_drafts;
    let editors = (app.dirty_editors_under(target, fold).into_iter())
        .map(|editor| crate::library::state::editor_label(rows, &editor));
    let documents = (Signex::library_folder_roots(target).into_iter())
        .flat_map(|root| app.unsaved_documents(&root, fold))
        .map(|path| crate::app::state::sheet_refs::file_label(&path));
    editors.chain(documents).collect()
}

fn dirty_editors_under(
    app: &Signex,
    target: &std::path::Path,
    fold: CaseFold,
) -> Vec<crate::library::state::EditorAddress> {
    app.library
        .dirty_editors_matching(&app.document_state.row_drafts, |root| {
            path_is_under(root, target, fold)
        })
}

fn report_editors_lost_to_delete(
    app: &Signex,
    target: &std::path::Path,
    fold: CaseFold,
    deleted: bool,
) {
    for editor in app.dirty_editors_under(target, fold) {
        let label = crate::library::state::editor_label(&app.document_state.row_drafts, &editor);
        let line = if deleted {
            format!(
                "Deleted library {}: unsaved edits to {label} were discarded with it.",
                target.display()
            )
        } else {
            format!(
                "Library {} was already gone from disk: unsaved edits to {label} were \
                     discarded when it was closed.",
                target.display()
            )
        };
        crate::diagnostics::log_warning(line);
    }
}

fn forget_deleted_library_folders(
    app: &mut Signex,
    dir: &std::path::Path,
    left: &[std::path::PathBuf],
    fold: CaseFold,
) -> Vec<iced::Task<Message>> {
    let roots: Vec<_> = known_folders()
        .into_iter()
        .map(|(folder, _)| dir.join(folder))
        .collect();
    let gone = |p: &std::path::Path| {
        roots.iter().any(|r| path_is_under(p, r, fold))
            // The library's own folder is listed as left once it is empty.
            && !(left.iter().filter(|l| *l != dir)).any(|l| path_is_under(p, l, fold))
    };
    app.drop_documents_where(dir, fold, gone)
}

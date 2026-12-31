//! Overwrite (or Re-create) of the File Changed on Disk card: the document
//! is saved over what the refused save found, by the kind the file is
//! (`OpenDocumentKind::begin_overwrite`).
//! See `docs/architecture/external-change.md`.

use std::path::Path;

use iced::Task;

use super::save::file_label;
use crate::app::state::document_kinds::document_kinds;
use crate::app::{Message, Signex};

/// Overwrite the file at `path`. A file no kind takes, such as
/// `.standard_sch`, is saved as a sheet.
pub(super) fn overwrite_at(app: &mut Signex, path: &Path) -> Task<Message> {
    document_kinds()
        .into_iter()
        .find_map(|kind| kind.begin_overwrite(app, path))
        .unwrap_or_else(|| overwrite_sheet_at(app, path))
}

/// Say in Messages that the file at `path` is overwritten. A notebook and an
/// Export Job say it in their own words instead.
pub(crate) fn log_overwriting(path: &Path) {
    let name = file_label(path);
    crate::diagnostics::log_info(format!("[save] Overwriting {name} as the user chose"));
}

/// `begun`, or the card of a save that could not begin, under the log label
/// `context`.
fn begun_or_said(
    app: &mut Signex,
    begun: anyhow::Result<Task<Message>>,
    context: &str,
) -> Task<Message> {
    begun.unwrap_or_else(|error| {
        app.report_save_failure(context, &error);
        Task::none()
    })
}

pub(crate) fn overwrite_sheet_at(app: &mut Signex, path: &Path) -> Task<Message> {
    log_overwriting(path);
    let begun = app.begin_schematic_save_unchecked(path.to_path_buf());
    begun_or_said(app, begun, "Failed to save active document")
}

pub(crate) fn overwrite_board_at(app: &mut Signex, path: &Path) -> Task<Message> {
    log_overwriting(path);
    let begun = app.begin_pcb_save_unchecked(path.to_path_buf());
    let begun = begun.map(|task| {
        task.unwrap_or_else(|| {
            let name = file_label(path);
            crate::diagnostics::log_info(format!(
                "[save] {name} has no unsaved changes; nothing was written"
            ));
            Task::none()
        })
    });
    begun_or_said(app, begun, "Failed to save active document")
}

pub(crate) fn overwrite_project_at(app: &mut Signex, path: &Path) -> Task<Message> {
    log_overwriting(path);
    let begun = app.begin_project_save_unchecked(path);
    begun_or_said(app, begun, "Failed to save active document")
}

/// A symbol or footprint keeps merging the primitives it did not change
/// (#3197).
pub(crate) fn overwrite_primitive_at(app: &mut Signex, path: &Path) -> Task<Message> {
    log_overwriting(path);
    let begun = app.save_primitive_overwriting_their_changes(path);
    begun_or_said(app, begun, "Save failed")
}

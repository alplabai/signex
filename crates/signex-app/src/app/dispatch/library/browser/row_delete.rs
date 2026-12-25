//! Library Browser Delete Row: the confirmed delete runs on a worker (#893).

use super::*;
use crate::library::refresh::RefreshFollowUp;
use crate::library::writes::{WriteFailure, WriteKind, write_task};

impl Signex {
    /// Confirm step: delete the row through `adapter.delete_row` on a
    /// worker. The confirm card closes at once (the decision is taken and
    /// its inputs are captured here); the selection and the caches follow
    /// the result.
    pub(in crate::app::dispatch::library) fn handle_browser_delete_row_confirm(
        &mut self,
        library_path: std::path::PathBuf,
        table: String,
        row_id: RowId,
    ) -> Task<Message> {
        handle_browser_delete_row_confirm(self, library_path, table, row_id)
    }

    /// The delete finished.
    pub(in crate::app::dispatch::library) fn row_deleted(
        &mut self,
        library_path: std::path::PathBuf,
        table: String,
        row_id: RowId,
        outcome: Result<Option<u64>, WriteFailure>,
    ) -> Task<Message> {
        row_deleted(self, library_path, table, row_id, outcome)
    }
}

fn handle_browser_delete_row_confirm(
    app: &mut Signex,
    library_path: std::path::PathBuf,
    table: String,
    row_id: RowId,
) -> Task<Message> {
    if app.refuse_read_only_write(&library_path) {
        return Task::none();
    }
    if app.library.library_at(&library_path).is_none() {
        tracing::warn!(
            target: "signex::library",
            path = %library_path.display(),
            "browser delete: library not mounted"
        );
        return Task::none();
    }
    // The revision the user saw: the server refuses the delete if the
    // row has been saved by someone else since.
    let base_revision = app
        .library
        .library_at(&library_path)
        .and_then(|lib| lib.tables.get(&table))
        .and_then(|rows| rows.iter().find(|r| RowId::from_uuid(r.row_id) == row_id))
        .and_then(|row| row.server_revision);
    if let Some(state) = app.library.library_browsers.get_mut(&library_path) {
        state.delete_confirm = None;
    }
    // Refused, the row stays and Messages says why.
    let Ok(permit) = app.permit_library_write(&library_path) else {
        return Task::none();
    };
    let kind = WriteKind::RowDeleted {
        table: table.clone(),
        row_id,
    };
    write_task(
        &mut app.library,
        &library_path,
        permit,
        kind,
        move |adapter| {
            adapter
                .delete_row(&table, row_id, base_revision, "delete row")
                .map(|()| None)
        },
    )
}

fn row_deleted(
    app: &mut Signex,
    library_path: std::path::PathBuf,
    table: String,
    row_id: RowId,
    outcome: Result<Option<u64>, WriteFailure>,
) -> Task<Message> {
    let refresh = app.refresh_library_task(&library_path, RefreshFollowUp::Nothing);
    match outcome {
        Ok(_) => {
            tracing::info!(
                target: "signex::library",
                path = %library_path.display(),
                table = %table,
                row = %row_id,
                "browser delete: row removed"
            );
            app.library.writes.forget(&library_path, row_id);
            if let Some(state) = app.library.library_browsers.get_mut(&library_path) {
                if state.selected_row == Some(row_id) {
                    state.selected_row = None;
                }
                // Drop any cached cell-edit buffers for the gone row.
                state.cell_edit.retain(|(rid, _), _| *rid != row_id);
            }
        }
        Err(failure) => {
            crate::diagnostics::log_warning(format!(
                "Row {row_id} was not deleted: {} (table {table}, {})",
                failure.reason,
                library_path.display()
            ));
            // The cache holds the revision the refusal was based on, so
            // a retry would be refused again: the refresh above re-reads
            // the rows.
            app.sync_diagnostics_panel_ctx();
        }
    }
    refresh
}

//! The result of a library write that a worker ran (#893): route it to the
//! handler of the mutation that started it, and the quit wait for writes
//! still running.

use iced::Task;

use super::browser::SavedCell;
use super::new_row::CreatedRow;
use super::*;
use crate::library::writes::{PreviewRowSave, QUIT_WAIT, WriteDone, WriteKind};

impl Signex {
    /// A library write finished: apply its outcome to the Model.
    pub(super) fn handle_write_finished(&mut self, done: WriteDone) -> Task<Message> {
        handle_write_finished(self, done)
    }

    fn apply_write(
        &mut self,
        library_path: std::path::PathBuf,
        kind: WriteKind,
        outcome: crate::library::writes::WriteOutcome,
        row: Option<Box<signex_library::ComponentRow>>,
        cascaded_elsewhere: crate::library::writes::CascadedElsewhere,
    ) -> Task<Message> {
        apply_write(self, library_path, kind, outcome, row, cascaded_elsewhere)
    }

    /// Quit path: wait (bounded) for the library writes still running on
    /// workers, then run `next`. A write is cut off by the exit between its
    /// file rewrite and its commit, which leaves `.git/index.lock` behind
    /// and the change uncommitted. The libraries are looked at on the
    /// worker, when the wait starts, so one that got a write while the
    /// saves before this step were awaited is waited for too.
    pub(crate) fn wait_for_library_writes_then(&mut self, next: Task<Message>) -> Task<Message> {
        wait_for_library_writes_then(self, next)
    }
}

fn handle_write_finished(app: &mut Signex, done: WriteDone) -> Task<Message> {
    let WriteDone {
        library_path,
        kind,
        outcome,
        row,
        cascaded_elsewhere,
        commits,
        claim,
    } = done;
    app.library.note_commits(commits);
    // Before what waits on this write resumes in this same update.
    drop(claim);
    let task = app.apply_write(library_path, kind, outcome, row, cascaded_elsewhere);
    // A library whose close waited for its writes goes now.
    app.close_libraries_whose_writes_are_done();
    task
}

fn apply_write(
    app: &mut Signex,
    library_path: std::path::PathBuf,
    kind: WriteKind,
    outcome: crate::library::writes::WriteOutcome,
    row: Option<Box<signex_library::ComponentRow>>,
    cascaded_elsewhere: crate::library::writes::CascadedElsewhere,
) -> Task<Message> {
    match kind {
        WriteKind::RowDeleted { table, row_id } => {
            app.row_deleted(library_path, table, row_id, outcome)
        }
        WriteKind::RowCreated {
            table,
            row_id,
            internal_pn,
            unbound,
            then,
        } => app.row_created(
            library_path,
            CreatedRow {
                table,
                row_id,
                internal_pn,
                unbound,
                then,
            },
            outcome,
        ),
        WriteKind::ModalRowSaved { address } => app.modal_row_saved(address, outcome),
        WriteKind::CellSaved {
            table,
            row_id,
            column,
            typed,
            saved,
        } => app.cell_saved(
            library_path,
            SavedCell {
                table,
                row_id,
                column,
                typed,
                saved,
                written: row,
            },
            outcome,
        ),
        WriteKind::RowCommand {
            table,
            row_id,
            saved,
        } => app.row_command_saved(library_path, table, row_id, saved, row, outcome),
        WriteKind::TableCreated { name } => app.table_created(library_path, name, outcome),
        WriteKind::TableRenamed { old, new } => app.table_renamed(library_path, old, new, outcome),
        WriteKind::TableDeleted { name } => app.table_deleted(library_path, name, outcome),
        WriteKind::BrowserRowBound { address, .. } => app.browser_row_bound(address, outcome),
        WriteKind::PreviewRowBound { address, .. } => app.preview_row_bound(address, outcome),
        WriteKind::PreviewRowSaved {
            address,
            generation,
            batch,
            saved,
        } => {
            let saved = PreviewRowSave {
                cascaded_elsewhere,
                ..*saved
            };
            app.preview_row_saved(address, generation, batch, saved, row, outcome)
        }
    }
}

fn wait_for_library_writes_then(app: &mut Signex, next: Task<Message>) -> Task<Message> {
    let waiter = app.library.writes.idle_waiter();
    // Edit locks of rows open from a library server are given up once
    // those writes are done (best-effort; an unreleased lock expires).
    let next = app.release_row_locks_then(next);
    Task::perform(
        async move {
            // A panicked wait is logged as a worker failure and counts as
            // done, so quit goes on.
            crate::app::worker_join::wait_finished(
                "Quit: library write wait",
                // ast-grep-ignore: no-raw-blocking-spawn (wait_all_idle reads the clock itself; census edit rule)
                tokio::task::spawn_blocking(move || waiter.wait_all_idle(QUIT_WAIT))
                    .await
                    .map_err(|error| error.to_string()),
            )
        },
        |idle| {
            if !idle {
                crate::diagnostics::log_warning(format!(
                    "Quit: a library write was still running after {} s; exiting anyway.",
                    QUIT_WAIT.as_secs()
                ));
            }
            Message::noop()
        },
    )
    .chain(next)
}

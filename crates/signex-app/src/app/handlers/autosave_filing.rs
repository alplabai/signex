//! Moving the recovery copy of a document to another key of it (#4512): the
//! first save files it by the path of the file, and a save of the project
//! that writes another id files the copies of its never-saved documents under
//! that one. When a copy moves is decided in `app/state/copy_filing.rs`; the
//! moves run here, off the UI thread.

use std::path::PathBuf;

use iced::Task;
use signex_io::CopyMove;

use super::autosave::start_remove_under;
use crate::app::core::recovery_filing::Refile;
use crate::app::core::recovery_names::CopyKey;
use crate::app::recovery_copies::RecoveryJob;
use crate::app::state::RefileEnd;
use crate::app::{Message, Signex};
use crate::autosave::{AutosaveMsg, AutosaveRefiled};

/// From now on the copy of `path` is filed under `to`: move the one under
/// `from` there, where the next run looks.
pub(super) fn file_copy_to(
    app: &mut Signex,
    path: PathBuf,
    from: CopyKey,
    to: CopyKey,
) -> Task<Message> {
    match app.document_state.refile_copy(&path, from, to) {
        Some(refile) => refile_task(app, refile),
        None => Task::none(),
    }
}

/// Move the copies whose key a landed save of their project changed.
pub(super) fn start_due_refiles(app: &mut Signex) -> Task<Message> {
    let due = app.document_state.take_due_refiles();
    Task::batch(due.into_iter().map(|refile| refile_task(app, refile)))
}

fn refile_task(app: &Signex, refile: Refile) -> Task<Message> {
    let guard = app.document_state.autosave.track_job();
    let job = RecoveryJob::keeping(app, &[&refile.path]).filed_as(&refile.path, refile.from);
    let done = refile.clone();
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                let _guard = guard;
                run_refile(&job, &refile)
            })
            .await
            .map_err(|e| format!("the autosave move task failed: {e}"))
            .and_then(|result| result)
        },
        move |result| {
            Message::Autosave(AutosaveMsg::Refiled(AutosaveRefiled {
                refile: done.clone(),
                result,
            }))
        },
    )
}

/// Move the copy; whether one sits at the new key because of it.
fn run_refile(job: &RecoveryJob, refile: &Refile) -> Result<bool, String> {
    let moved = job.file_under(&refile.path, refile.to);
    if !refile.is_discarded() {
        return moved.map(|moved| moved == CopyMove::Landed);
    }
    // Saved or discarded while this ran, perhaps by a quit that handles no
    // completion message. As for a rename, only a copy this move brought in
    // is removed at its new key.
    match moved {
        Ok(CopyMove::Landed) => job.remove_under(&refile.path, refile.to)?,
        Ok(CopyMove::NothingToMove | CopyMove::TakenResolved) => {}
        Err(_) => job.remove(&refile.path)?,
    }
    Ok(false)
}

/// A move to another key ended. The document may have been saved or its copy
/// discarded since, and its key may have changed again.
pub(super) fn copy_refiled(app: &mut Signex, done: AutosaveRefiled) -> Task<Message> {
    let AutosaveRefiled { refile, result } = done;
    let has_landed = match result {
        Ok(has_landed) => Some(has_landed),
        Err(reason) => {
            app.report_autosave_failure(&format!(
                "{reason}. The recovery copy was kept under its old name."
            ));
            None
        }
    };
    match app.document_state.copy_refiled(&refile, has_landed) {
        RefileEnd::Settled => Task::none(),
        RefileEnd::Remove(filed_as) => start_remove_under(app, refile.path, filed_as),
        RefileEnd::Onward { from, to } => file_copy_to(app, refile.path, from, to),
    }
}

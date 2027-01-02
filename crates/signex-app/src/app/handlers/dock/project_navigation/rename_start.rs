//! The start of a file rename: the refusals that need the store's admission,
//! the slot in `pending_path_ops`, and the worker (write-ledger.md, Stage E).
//! The worker runs once no save of its files does; nothing on disk or in
//! memory has changed until `rename_apply` hears of the end.

use std::path::{Path, PathBuf};

use iced::Task;

use crate::app::path_op_jobs::{ListedAs, RetargetJob, Retargeted, run_blocking};
use crate::app::path_ops::{
    FileRenameDone, FileRenameKind, FileRenameRequest, PathOpKind, RenameIoError,
};
use crate::app::state::ProjectId;
use crate::app::{Message, RenameDialogState, RenameMsg, Signex};

/// A registered rename and the files its worker reads or writes.
struct Starting {
    request: FileRenameRequest,
    owner: ProjectId,
    project_file: PathBuf,
    parent_candidates: Vec<PathBuf>,
    parents_to_read: Vec<PathBuf>,
}

/// Register the move and return the task that runs it. Nothing on disk or in
/// memory has changed yet: the dialog stays open and `rename_apply` finishes
/// the job.
pub(super) fn start_file_rename(
    app: &mut Signex,
    state: &RenameDialogState,
    to: PathBuf,
    new_name: String,
    kind: FileRenameKind,
) -> Task<Message> {
    let from = state.target_path.clone();
    let asked_by = app.command_subject();
    let row = state.tree_path.first().copied();
    let FileRenameKind::Document(plan) = &kind;
    let admit = |owner| {
        app.path_op_files(owner, &from, "renamed", asked_by.clone())
            .map(|files| move |file: &Path| files.covers(file))
    };
    let docs = &app.document_state;
    let (owner, project_file) = match docs.check_rename_start(row, [&from, &to], plan, admit) {
        Ok(owner) => owner,
        Err(refusal) => {
            app.set_rename_error(&refusal);
            crate::diagnostics::log_warning(format!("[rename] refused: {refusal}"));
            return Task::none();
        }
    };
    let parents_to_read = app.document_state.unopened_parents(plan);
    // Every page the worker scans and the project file it rewrites are held.
    let parent_candidates = app.disk_parent_candidates(Some(owner), plan, &from);
    let mut dependents = parent_candidates.clone();
    dependents.push(project_file.clone());
    let moved = [from.clone(), to.clone()];
    let started =
        (app.document_state).register_rename(PathOpKind::Rename, owner, moved, dependents);
    let request = FileRenameRequest {
        id: started.id,
        from,
        to,
        new_name,
        owner: Some(owner),
        kind,
        asked_by,
    };
    let starting = Starting {
        request,
        owner,
        project_file,
        parent_candidates,
        parents_to_read,
    };
    app.start_once_saved(started.files, move |app| run(app, starting))
}

/// Admit it again, now that the older saves ended, and hand it to a worker.
fn run(app: &mut Signex, starting: Starting) -> Task<Message> {
    let Starting {
        request,
        owner,
        project_file,
        parent_candidates,
        parents_to_read,
    } = starting;
    let asked_by = request.asked_by.clone();
    let files = match app.path_op_files(owner, &request.from, "renamed", asked_by) {
        Ok(files) => files,
        Err(why) => return Task::done(ended(request, RenameIoError::Os(why).into())),
    };
    let FileRenameKind::Document(plan) = &request.kind;
    let paths = (parent_candidates.iter().map(PathBuf::as_path))
        .chain([request.from.as_path(), project_file.as_path()]);
    let job = RetargetJob {
        from: request.from.clone(),
        to: request.to.clone(),
        listed_as: ListedAs::Document,
        is_move: true,
        known: app.known_on_disk(paths),
        project_file,
        fold: app.document_state.fold_for_project(owner),
        rewrites: plan.rewrites.clone(),
        parent_candidates,
        parents_to_read,
        deadline: Signex::path_op_deadline(),
    };
    Task::perform(run_blocking(move || job.run(&files)), move |joined| {
        ended(
            request,
            joined.unwrap_or_else(|why| RenameIoError::Os(why).into()),
        )
    })
}

fn ended(request: FileRenameRequest, done: Retargeted) -> Message {
    Message::Rename(RenameMsg::FileRenamed(Box::new(FileRenameDone {
        request,
        result: done.result,
        parents: done.parents,
        parent_disk: done.parent_disk,
    })))
}

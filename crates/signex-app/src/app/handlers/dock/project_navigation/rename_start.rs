//! The start of a file rename: the refusals that need the store's admission,
//! the slot in `pending_path_ops`, and the worker (write-ledger.md, Stage E).
//! The worker runs once no save of its files does; nothing on disk or in
//! memory has changed until `rename_apply` hears of the end.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_commands::admission::Subject;

use crate::app::path_op_jobs::{ListedAs, RetargetJob, Retargeted, run_blocking};
use crate::app::path_ops::{
    FileRenameDone, FileRenameKind, FileRenameRequest, PathOpKind, ReferencePlan, RenameIoError,
};
use crate::app::state::ProjectId;
use crate::app::state::document_kinds::is_sheet_file;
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
    let owner = row.and_then(|row| app.document_state.projects.get(row));
    let owner = owner.map(|project| (project.id, project.path.clone()));
    let FileRenameKind::Document(plan) = &kind;
    let checked = owner
        .ok_or_else(|| "The owning project is no longer open.".to_string())
        .and_then(|(id, file)| {
            check_start(app, id, &file, [&from, &to], plan, &asked_by).map(|()| (id, file))
        });
    let (owner, project_file) = match checked {
        Ok(owner) => owner,
        Err(refusal) => {
            app.set_rename_error(&refusal);
            crate::diagnostics::log_warning(format!("[rename] refused: {refusal}"));
            return Task::none();
        }
    };
    let parents_to_read = app.unopened_rewrite_parents(plan);
    // Every page the worker scans and the project file it rewrites are
    // registered, so opening or saving one meanwhile is refused instead of
    // racing the rewrite: a saved reference may exist only on disk (#1849).
    let parent_candidates = app.disk_parent_candidates(Some(owner), plan, &from, is_sheet_file);
    let mut dependents = parent_candidates.clone();
    dependents.push(project_file.clone());
    let fold = app.document_state.fold_for_project(owner);
    let moved = vec![from.clone(), to.clone()];
    let files = [moved.clone(), dependents.clone()].concat();
    let id = app.document_state.pending_path_ops.begin_with_dependents(
        PathOpKind::Rename,
        moved,
        dependents,
        fold,
    );
    // A background read of the old file (project Replace) is out of date.
    app.document_state.note_documents_changed();
    let request = FileRenameRequest {
        id,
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
    app.start_once_saved(files, move |app| run(app, starting))
}

/// Why the rename cannot start; nothing has moved yet.
fn check_start(
    app: &Signex,
    owner: ProjectId,
    project_file: &Path,
    [from, to]: [&Path; 2],
    plan: &ReferencePlan,
    asked_by: &Subject,
) -> Result<(), String> {
    // A board already open at the new name, though its file is not on
    // disk (an unsaved board) (#2971).
    if app.document_state.pcb_path_clash(from, to) {
        return Err("A board with that name is already open.".into());
    }
    // The same for a diagram, whose edits stay held with its tab closed.
    if app.document_state.block_diagram_path_clash(from, to) {
        return Err("A block diagram with that name is open or has unsaved changes.".into());
    }
    (app.refuse_start_while_path_op(project_file, "renamed")).map_err(|error| error.to_string())?;
    // Its save would put the old name back (#1821).
    if app.document_state.document_saves.is_saving(project_file) {
        return Err("The project file is still being saved; try again in a moment.".into());
    }
    let files = app.path_op_files(owner, from, "renamed", asked_by.clone())?;
    // A parent the store may not write would keep the old name for good.
    match plan.rewrites.iter().find(|r| !files.covers(&r.parent)) {
        Some(outside) => Err(format!(
            "{} places this sheet and lies outside the project folder, so it could not follow \
             the new name.",
            outside.parent.display()
        )),
        None => Ok(()),
    }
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

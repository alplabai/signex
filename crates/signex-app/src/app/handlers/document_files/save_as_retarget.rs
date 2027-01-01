//! The worker half of a Save As that takes the old sheet's place in its
//! project (#1824, #1849): the saved project file, then the saved parents,
//! as one store operation without a move (write-ledger.md, Stage E).

use std::path::PathBuf;

use iced::Task;
use signex_commands::admission::Subject;

use super::save::file_label;
use crate::app::contracts::SaveAsProjectPatched;
use crate::app::file_extension::is_snxsch;
use crate::app::path_op_jobs::{ListedAs, RetargetJob, Retargeted, run_blocking};
use crate::app::path_ops::{PathOpKind, ReferencePlan, RenameIoError};
use crate::app::state::ProjectId;
use crate::app::{FileMsg, Message, Signex};

/// A Save As of `from` to `to`, whose project entry and parents follow.
pub(super) struct SaveAsRetarget {
    pub project_id: ProjectId,
    pub project_file: PathBuf,
    pub from: PathBuf,
    pub to: PathBuf,
    pub plan: ReferencePlan,
    pub asked_by: Subject,
}

impl SaveAsRetarget {
    /// Patch the saved project file on a worker, or, when the file is busy,
    /// leave the change in memory for the user to save.
    pub(super) fn begin(self, app: &mut Signex) -> Task<Message> {
        let saves = &app.document_state.document_saves;
        let pending = &app.document_state.pending_path_ops;
        let is_busy = saves.is_saving(&self.project_file)
            || pending.blocking_start(&self.project_file).is_some();
        if is_busy {
            app.repoint_parents_in_memory(self.project_id, &self.from, &self.to);
            app.repoint_in_memory(self.project_id, &self.from, &self.to, true);
            crate::diagnostics::log_warning(format!(
                "[save-as] The project file is busy; save the project to list {}",
                file_label(&self.to)
            ));
            return Task::none();
        }
        // The project file and the saved parents are registered for the whole
        // run, so a save, a rename or an Add New of one started meanwhile is
        // refused. A parent a move or delete is still working on is no
        // candidate: it follows in memory.
        let candidates =
            app.disk_parent_candidates(Some(self.project_id), &self.plan, &self.from, is_snxsch);
        let mut dependents = candidates.clone();
        dependents.push(self.project_file.clone());
        let fold = app.document_state.fold_for_project(self.project_id);
        app.document_state.pending_path_ops.begin_with_dependents(
            PathOpKind::SaveAsSheet,
            vec![self.to.clone()],
            dependents.clone(),
            fold,
        );
        app.start_once_saved(dependents, move |app| self.run(app, candidates))
    }

    fn run(self, app: &mut Signex, parent_candidates: Vec<PathBuf>) -> Task<Message> {
        let asked_by = self.asked_by.clone();
        let files = app.path_op_files(self.project_id, &self.project_file, "updated", asked_by);
        let files = match files {
            Ok(files) => files,
            Err(why) => return Task::done(self.ended(RenameIoError::Os(why).into())),
        };
        let paths =
            (parent_candidates.iter().map(PathBuf::as_path)).chain([self.project_file.as_path()]);
        let job = RetargetJob {
            from: self.from.clone(),
            to: self.to.clone(),
            listed_as: ListedAs::Document,
            is_move: false,
            project_file: self.project_file.clone(),
            fold: app.document_state.fold_for_project(self.project_id),
            rewrites: self.plan.rewrites.clone(),
            known: app.known_on_disk(paths),
            parent_candidates,
            parents_to_read: Vec::new(),
            deadline: Signex::path_op_deadline(),
        };
        Task::perform(run_blocking(move || job.run(&files)), move |joined| {
            self.ended(joined.unwrap_or_else(|why| RenameIoError::Os(why).into()))
        })
    }

    fn ended(self, done: Retargeted) -> Message {
        Message::File(FileMsg::SaveAsProjectPatched(Box::new(
            SaveAsProjectPatched {
                project_id: self.project_id,
                from: self.from,
                to: self.to,
                result: done.result.map_err(|error| error.to_string()),
                plan: self.plan,
                parent_disk: done.parent_disk,
                asked_by: self.asked_by,
            },
        )))
    }
}

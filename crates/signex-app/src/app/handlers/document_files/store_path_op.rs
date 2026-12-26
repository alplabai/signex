//! The store half of a rename, a delete or a Save As's re-point
//! (write-ledger.md, Stages E to G): admitted for the subject that asked,
//! for the one project folder it works in. A folder that is not bound and a
//! file outside it are refused with the reason, never handled another way.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use signex_commands::admission::Subject;
use signex_io::{Listed, OperationOutcome, RemoveEntry, RetargetEntry};

use super::save_port::{SavePlace, UnboundSave, admit_save, no_store};
use super::store_create::{OTHER_ANSWER, StoreFiles, key_of, words};
use crate::app::Signex;
use crate::app::core::ports::admission::{Admitted, EffectTarget};
use crate::app::core::ports::effect::{Effect, EffectResult, SAVE_OVERDUE_AFTER};
use crate::app::root_binding::folder_key;
use crate::app::state::ProjectId;
use crate::io_ports::TimeLimit;
use crate::persist::ContentHash;

/// Why no path operation on a file can run, as its dialog and Messages say
/// it. `done` is what would have been done ("renamed").
fn refusal_text(file: &Path, done: &str, refused: &anyhow::Error) -> String {
    let Some(unbound) = UnboundSave::find(refused) else {
        return format!("{} was not {done}: {refused:#}", file.display());
    };
    let reason = unbound.reason.as_ref().map_or_else(
        || "Messages says why the folder was not bound".to_string(),
        ToString::to_string,
    );
    format!(
        "{} was not {done}: its project folder {} is not bound for writing ({reason}). Save \
         Project As copies the project to a folder you pick, on a local drive if this one \
         cannot be bound",
        file.display(),
        unbound.folder.display()
    )
}

impl Signex {
    /// The store's files of `project`, for one operation on `file` asked by
    /// `asked_by`; `Err` says why it cannot be `done`.
    pub(crate) fn path_op_files(
        &self,
        project: ProjectId,
        file: &Path,
        done: &str,
        asked_by: Subject,
    ) -> Result<StoreFiles, String> {
        open_project_files(self, project, file, done, asked_by)
    }

    /// [`Self::path_op_files`] to undo an operation on `file`: its project
    /// may be closed by now, and its `folder` stays bound until the undo ends.
    pub(crate) fn undo_files(
        &self,
        project: ProjectId,
        folder: PathBuf,
        file: &Path,
        asked_by: Subject,
    ) -> Result<StoreFiles, String> {
        undo_files(self, project, folder, file, asked_by)
    }

    /// The store's hands of a delete of `target` in `project` asked by
    /// `asked_by`: its files, and the delete's own grant. `target` may lie
    /// outside the folder, where the delete itself refuses it.
    pub(crate) fn delete_files(
        &self,
        project: ProjectId,
        target: &Path,
        asked_by: &Subject,
    ) -> Result<DeleteFiles, String> {
        delete_files(self, project, target, asked_by)
    }

    /// What each open document among `paths` was read from or last saved as.
    /// An operation that finds other content stops (C6).
    pub(crate) fn known_on_disk<'a>(
        &self,
        paths: impl IntoIterator<Item = &'a Path>,
    ) -> HashMap<PathBuf, ContentHash> {
        known_on_disk(self, paths)
    }

    /// When an operation started now counts as overdue.
    pub(crate) fn path_op_deadline() -> Instant {
        path_op_deadline()
    }
}

fn open_project_files(
    app: &Signex,
    project: ProjectId,
    file: &Path,
    done: &str,
    asked_by: Subject,
) -> Result<StoreFiles, String> {
    (app.document_state.project_by_id(project))
        .map(|open| open.dir().to_path_buf())
        .ok_or_else(|| anyhow::anyhow!("its project is not open any more"))
        .and_then(|folder| path_op_files(app, project, folder, file, asked_by))
        .map_err(|refused| refusal_text(file, done, &refused))
}

fn undo_files(
    app: &Signex,
    project: ProjectId,
    folder: PathBuf,
    file: &Path,
    asked_by: Subject,
) -> Result<StoreFiles, String> {
    path_op_files(app, project, folder, file, asked_by)
        .map_err(|refused| refusal_text(file, "renamed back", &refused))
}

fn delete_files(
    app: &Signex,
    project: ProjectId,
    target: &Path,
    asked_by: &Subject,
) -> Result<DeleteFiles, String> {
    let open = (app.document_state.project_by_id(project))
        .ok_or_else(|| anyhow::anyhow!("its project is not open any more"));
    open.and_then(|open| {
        let folder = open.dir().to_path_buf();
        let files = path_op_files(app, project, folder, &open.path, asked_by.clone())?;
        let grant = (app.document_state.admit_delete(asked_by, project))
            .map_err(|refused| anyhow::anyhow!("it was not admitted: {refused}"))?;
        Ok(DeleteFiles { files, grant })
    })
    .map_err(|refused| refusal_text(target, "deleted", &refused))
}

fn known_on_disk<'a>(
    app: &Signex,
    paths: impl IntoIterator<Item = &'a Path>,
) -> HashMap<PathBuf, ContentHash> {
    let saves = &app.document_state.document_saves;
    (paths.into_iter())
        .filter_map(|path| Some((path.to_path_buf(), saves.baseline(path)?)))
        .collect()
}

fn path_op_deadline() -> Instant {
    TimeLimit::starting(SAVE_OVERDUE_AFTER).ends_at()
}

fn path_op_files(
    app: &Signex,
    project: ProjectId,
    folder: PathBuf,
    file: &Path,
    asked_by: Subject,
) -> anyhow::Result<StoreFiles> {
    let ports = app.effect_ports.clone().ok_or_else(no_store)?;
    anyhow::ensure!(
        !app.agent.journal_binds_running.contains(&project),
        "its project folder is still being bound; try again in a moment"
    );
    let place = SavePlace {
        project: Some(project),
        folder: folder.clone(),
        sheet: file.to_path_buf(),
        is_save_as: false,
    };
    let save = admit_save(app, ports, &folder, &place, asked_by, EffectTarget::Under)?;
    anyhow::ensure!(
        is_below(file, &folder),
        "it lies outside the project folder {}",
        folder.display()
    );
    Ok(StoreFiles::under(save, folder))
}

/// Whether `file` is named below `folder`, by the names alone.
fn is_below(file: &Path, folder: &Path) -> bool {
    match (folder_key(file), folder_key(folder)) {
        (Some(file), Some(folder)) => file != folder && file.starts_with(&folder),
        _ => false,
    }
}

/// What a delete works with: the project's files as any save reads them, and
/// the grant that alone removes (write-ledger.md, Stage G).
pub(crate) struct DeleteFiles {
    pub files: StoreFiles,
    grant: Admitted,
}

impl DeleteFiles {
    /// As [`StoreFiles::retarget`], for a removal.
    pub(crate) fn remove(&self, plan: RemoveEntry) -> Result<OperationOutcome, String> {
        let removal = Effect::RemoveEntry(plan);
        operation_outcome(self.files.ask_with(&self.grant, removal)?)
    }
}

fn operation_outcome(answer: EffectResult) -> Result<OperationOutcome, String> {
    match answer {
        EffectResult::PathOperation(outcome) => Ok(outcome),
        _ => Err(OTHER_ANSWER.into()),
    }
}

impl StoreFiles {
    /// Whether `file` lies below the folder these files were admitted for.
    pub(crate) fn covers(&self, file: &Path) -> bool {
        is_below(file, self.folder())
    }

    /// What `folder` holds, not what its own folders hold.
    pub(crate) fn list(&self, folder: &Path) -> Result<Vec<Listed>, String> {
        match self.ask(Effect::ListFolder(key_of(folder)?))? {
            EffectResult::FolderListed(listed) => listed.map_err(|failure| words(&failure)),
            _ => Err(OTHER_ANSWER.into()),
        }
    }

    /// Run `plan` and tell what it did, key by key; `Err` when it was not
    /// issued or the store gave no answer.
    pub(crate) fn retarget(&self, plan: RetargetEntry) -> Result<OperationOutcome, String> {
        operation_outcome(self.ask(Effect::RetargetEntry(plan))?)
    }
}

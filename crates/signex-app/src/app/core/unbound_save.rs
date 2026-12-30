//! A save refused because its folder is not bound for writing, as data. The
//! rule that refuses it is in `app/state/save_plan.rs`.

use std::path::PathBuf;

use signex_io::BindRefusal;

use super::project_id::ProjectId;

/// A save of a project sheet refused because the project's folder is not
/// bound: it is never written another way. The card offers Save Project As.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct UnboundSave {
    /// The project whose folder it is; `None` for a sheet of no project.
    pub project: Option<ProjectId>,
    pub sheet: PathBuf,
    pub folder: PathBuf,
    /// Why the store refused the folder; `None` when it gave no answer.
    pub reason: Option<BindRefusal>,
}

impl std::fmt::Display for UnboundSave {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let reason = self.why();
        let (whose, way_out) = if self.project.is_some() {
            (
                "its project folder",
                "Save Project As copies the project to a folder you pick, on a local drive if \
                 this one cannot be bound, and opens the copy",
            )
        } else {
            (
                "the folder",
                "Save As writes it to a folder you pick, on a local drive if this one cannot \
                 be bound, and goes on there. Or give this folder write access and save again",
            )
        };
        write!(
            f,
            "{} was not saved: {whose} {} is not bound for writing ({reason}), so the save is \
             refused rather than written another way. Your edits are kept. {way_out}",
            self.sheet.display(),
            self.folder.display()
        )
    }
}

impl std::error::Error for UnboundSave {}

impl UnboundSave {
    /// Why the folder is not bound, as far as the store said.
    pub(crate) fn why(&self) -> String {
        self.reason.as_ref().map_or_else(
            || "Messages says why the folder was not bound".to_string(),
            ToString::to_string,
        )
    }

    /// The refusal inside `error`'s chain, if the save failed on one.
    pub(crate) fn find(error: &anyhow::Error) -> Option<&Self> {
        error.chain().find_map(|cause| cause.downcast_ref::<Self>())
    }
}

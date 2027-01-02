//! Whether an edit that rests on a project's sheets may be made now: the one
//! decision of the variant commands and of the window's variant edits.

use std::path::Path;

use signex_i18n_ids::{MessageId, Translatable, ids};

use super::{DocumentState, LoadedProject, ProjectId, ProjectReads, Settled};

impl Settled {
    /// Whether what asked about the files in `folder` may go on: `false` when
    /// it has to wait first, refused when waiting does not help.
    pub(crate) fn may_go_on(
        self,
        folder: &Path,
        behind_files: MessageId,
        behind_switch: MessageId,
    ) -> Result<bool, Translatable> {
        match self {
            Self::Yes => Ok(true),
            Self::NotYet => Ok(false),
            Self::BehindItsFiles => {
                let reason = Translatable::new(behind_files);
                Err(reason.arg("folder", folder.display().to_string()))
            }
            Self::SheetBehindSwitch(document) => {
                let reason = Translatable::new(behind_switch);
                Err(reason.arg("file", document.display().to_string()))
            }
        }
    }
}

impl DocumentState {
    /// Whether an edit that rests on the sheets of `project` may be made:
    /// `false` while its documents are still changing.
    pub(crate) fn may_edit_by_sheets(&self, project: &LoadedProject) -> Result<bool, Translatable> {
        self.may_edit_by(project, ProjectReads::Sheets)
    }

    /// [`Self::may_edit_by_sheets`] for an edit that rests on what `reads`
    /// names.
    fn may_edit_by(
        &self,
        project: &LoadedProject,
        reads: ProjectReads,
    ) -> Result<bool, Translatable> {
        self.settled(project, reads).may_go_on(
            project.dir(),
            ids::COMMAND_NEEDS_EDIT_BEHIND_FILES,
            ids::COMMAND_NEEDS_EDIT_SHEET_BEHIND_SWITCH,
        )
    }

    /// [`Self::may_edit_by_sheets`] for an edit that does not wait: refused
    /// while the documents are still changing too. A closed project is left
    /// to the edit itself, which says so.
    pub(crate) fn refuse_unsettled_edit(&self, project: ProjectId) -> Result<(), Translatable> {
        self.refuse_unsettled_edit_by(project, ProjectReads::Sheets)
    }

    /// [`Self::refuse_unsettled_edit`] for an edit that rests on what
    /// `reads` names, such as a selection on a board.
    pub(crate) fn refuse_unsettled_edit_by(
        &self,
        project: ProjectId,
        reads: ProjectReads,
    ) -> Result<(), Translatable> {
        let Some(project) = self.project_by_id(project) else {
            return Ok(());
        };
        if self.may_edit_by(project, reads)? {
            return Ok(());
        }
        Err(Translatable::new(ids::COMMAND_NEEDS_EDIT_STILL_CHANGING))
    }
}

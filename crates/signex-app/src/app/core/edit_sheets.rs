//! What the plan of an edit needs of its project, and the sheets read for it:
//! plain data the running edit keeps in `AgentEdits`. Who reads them is
//! `command/queries/reading_edit.rs`.

use signex_i18n_ids::Translatable;

use crate::app::core::project_id::ProjectId;
use crate::app::core::sheet_reads::SheetReads;

/// What the plan of an edit needs of its project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EditNeeds {
    /// The project as its files and open sheets have it: not while a branch
    /// switch runs, nor behind one. No sheet is read.
    OneState,
    /// That, and every sheet of it.
    Sheets,
}

/// The sheets of a project read for the plan of an edit.
#[derive(Debug)]
pub(crate) struct EditSheets {
    pub(crate) project: ProjectId,
    /// The reads, or why there are none.
    pub(crate) sheets: Result<SheetReads, Translatable>,
}

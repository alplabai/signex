//! The designators a project already uses, so the parts a sheet template
//! brings number on from them (#3456, mockup row 216: "Designators continue
//! from the next free number"). Taken on the update thread, read off it.

use std::collections::HashMap;
use std::path::PathBuf;

use crate::app::Signex;
use crate::app::project_sheets::{
    OpenSheets, assemble_project_sheets_quiet_from, open_sheets_snapshot, project_pages,
    project_root_sheet_path,
};
use crate::app::state::ProjectId;
use crate::app::state::scope::CaseFold;

/// A project's sheets as the worker reads them: the open ones with their
/// unsaved edits, the rest from disk.
#[derive(Debug, Clone)]
pub(crate) struct ProjectDesignators {
    open: OpenSheets,
    pages: Vec<PathBuf>,
    root: PathBuf,
    fold: CaseFold,
}

impl ProjectDesignators {
    /// The highest number in use per prefix over every sheet of the
    /// project: each part's own designator and those of its placements on a
    /// child sheet placed more than once. Blocking: reads the sheets that are
    /// not open.
    pub(crate) fn counters(&self) -> HashMap<String, u32> {
        let set =
            assemble_project_sheets_quiet_from(&self.open, &self.pages, &self.root, self.fold);
        let references = set.sheets.values().flat_map(|sheet| {
            sheet
                .symbols
                .iter()
                .filter(|symbol| !symbol.is_power)
                .flat_map(|symbol| {
                    std::iter::once(symbol.reference.as_str()).chain(
                        symbol
                            .valid_instance_entries()
                            .map(|(_, reference)| reference),
                    )
                })
        });
        signex_types::designator::seed_counters(references)
    }
}

impl Signex {
    /// The sheets of `project` for [`ProjectDesignators::counters`]; `None`
    /// when it is not open or lists no sheet.
    pub(crate) fn project_designators(&self, project: ProjectId) -> Option<ProjectDesignators> {
        let loaded = self.document_state.project_by_id(project)?;
        let pages = project_pages(Some(loaded));
        let root = project_root_sheet_path(loaded).or_else(|| pages.first().cloned())?;
        Some(ProjectDesignators {
            open: open_sheets_snapshot(&self.document_state),
            pages,
            root,
            fold: loaded.case_fold,
        })
    }
}

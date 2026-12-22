//! The designators a project already uses, so the parts a sheet template
//! brings number on from them (#3456, mockup row 216: "Designators continue
//! from the next free number"). Taken on the update thread, read off it.

use std::collections::HashMap;
use std::path::PathBuf;

use crate::app::Signex;
use crate::app::agent::{RunFolders, assemble_project_sheets_for_run, sheet_outside_run};
use crate::app::project_sheets::{
    OpenSheets, open_sheets_snapshot, project_pages, project_root_sheet_path,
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
    /// A headless run's folders: a project with a sheet outside them is
    /// refused whole, as a number counted without that sheet could be one
    /// it already uses.
    run: Option<RunFolders>,
}

impl ProjectDesignators {
    /// The highest number in use per prefix over every sheet of the
    /// project: each part's own designator and those of its placements on a
    /// child sheet placed more than once. Blocking: reads the sheets that are
    /// not open. `Err`: why it was refused in a headless run.
    pub(crate) fn counters(&self) -> Result<HashMap<String, u32>, String> {
        let (open, pages, root) = (&self.open, &self.pages, &self.root);
        let run = self.run.as_ref();
        let set = assemble_project_sheets_for_run(open, pages, root, self.fold, run);
        if let Some(why) = run.and_then(|run| sheet_outside_run(&set, run)) {
            return Err(why);
        }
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
        Ok(signex_types::designator::seed_counters(references))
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
            run: self.run_folders().cloned(),
        })
    }
}

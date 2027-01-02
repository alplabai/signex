//! The power tree run of the block diagram tab and its export pages (#1313):
//! the project's sheets are stitched off the UI thread as the BOM's are (open
//! sheets from memory, closed ones from disk, within the headless read limits
//! in a headless run or for an agent), then [`PowerTreePlan`] builds the tree
//! for the variant asked for.

use std::path::{Path, PathBuf};

use super::plan::PowerTreePlan;
use crate::app::Signex;
use crate::app::core::power_tree_read::PowerTreeRead;
use crate::app::project_sheets::{
    OpenSheets, assemble_project_sheets_guarded_from, open_sheets_snapshot, project_pages,
};
use crate::app::state::LoadedProject;
use crate::app::state::scope::CaseFold;

/// Everything the run needs, captured from memory so it can leave the UI
/// thread.
pub(crate) struct PowerTreeJob {
    open: OpenSheets,
    pages: Vec<PathBuf>,
    fold: CaseFold,
    /// The folder closed sheets must be read from, in a headless run or for
    /// an agent.
    confine: Option<PathBuf>,
    plan: PowerTreePlan,
}

impl Signex {
    /// The power tree run of `project` for `variant` (`None` is Base).
    pub(crate) fn power_tree_job(
        &self,
        project: &LoadedProject,
        variant: Option<String>,
    ) -> PowerTreeJob {
        let confined = self.is_confined();
        PowerTreeJob {
            open: open_sheets_snapshot(&self.document_state),
            pages: project_pages(Some(project)),
            fold: crate::app::state::project_case::fold_of(Some(project)),
            confine: confined.then(|| project.dir().to_path_buf()),
            plan: PowerTreePlan::of(project, variant),
        }
    }
}

impl PowerTreeJob {
    /// Stitch the project and build its power tree. Blocking. A sheet that
    /// cannot be read is named in the warnings; refused as
    /// [`PowerTreePlan::read`] is.
    pub(crate) fn read(self) -> Result<PowerTreeRead, String> {
        let root = self.plan.root()?;
        let confine = self.confine.as_deref();
        let guard = |path: &Path| {
            confine.map_or(Ok(()), |dir| {
                crate::app::document_ids::confined_read(dir, path)
                    .map_err(|why| format!("is not read: {why}"))
            })
        };
        let set =
            assemble_project_sheets_guarded_from(&self.open, &self.pages, root, self.fold, &guard);
        self.plan.read(&set)
    }
}

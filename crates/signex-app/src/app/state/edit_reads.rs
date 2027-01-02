//! What an edit's checks take from the disk reads made for it before it ran
//! (`command/edit_reads.rs` plans and starts them). Nothing is read here.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_library::PrimitiveRef;
use signex_types::image_asset::{ImageReadError, PickedImage};
use signex_types::pcb::Footprint;
use signex_types::schematic::SchematicSheet;

use super::commands::PlanRefusal;
use super::project_case::fold_of;
use super::reads::{ProjectReads, Settled, SheetReads, WholeRead};
use super::scope::{CaseFold, path_key_with};
use super::{DocumentState, EditNeeds, LoadedProject};
use crate::app::command::{EditReads, PartKey};
use crate::app::core::resolved_placement::ResolvedPlacement;
use crate::app::core::room_sheets::RoomSheets;
use crate::app::project_sheets::{
    ProjectSheetSet, assemble_project_sheets_quiet, project_pages, resolve_child_reference_quiet,
    resolve_netlist_root_for,
};

/// The refusal of a check whose read was not planned: never read in `update`.
const NOT_READ: &str = "a file this edit's check needs was not read first; retry";

impl DocumentState {
    fn edit_reads(&self) -> Option<&EditReads> {
        self.agent_edits.reads.as_deref()
    }

    /// The sheets of `project` for the plan of an edit, as they were read for
    /// it, or why they were not. The first plan is refused here with nothing
    /// applied: `run_operands` reads them and runs the command again.
    pub(crate) fn edit_sheets(&self, project: &LoadedProject) -> Result<&SheetReads, PlanRefusal> {
        self.needed_for_edit(project, EditNeeds::Sheets)
    }

    /// Go on with the plan of an edit of `project` that needs none of its
    /// sheets, unless the project is behind a branch switch. The first plan is
    /// refused here, as by [`Self::edit_sheets`].
    pub(crate) fn edit_one_state(&self, project: &LoadedProject) -> Result<(), PlanRefusal> {
        self.needed_for_edit(project, EditNeeds::OneState)
            .map(|_| ())
    }

    fn needed_for_edit(
        &self,
        project: &LoadedProject,
        needs: EditNeeds,
    ) -> Result<&SheetReads, PlanRefusal> {
        match &self.agent_edits.sheets {
            Some(read) if read.project == project.id => {
                (read.sheets.as_ref()).map_err(|why| PlanRefusal::Named(why.clone()))
            }
            _ => {
                let wanted = Some((project.id, needs));
                self.agent_edits.sheets_wanted.set(wanted);
                Err(NOT_READ.to_string().into())
            }
        }
    }

    /// The project of `sheet` for an edit's check: the prefetched read with
    /// the open sheets in their live state, else, when every sheet is open,
    /// assembled from memory. Never read here.
    pub(crate) fn edit_project_set(&self, sheet: &Path) -> Result<ProjectSheetSet, String> {
        let project = self
            .document_project(sheet)
            .ok_or("the sheet is in no project")?;
        self.refuse_two_states(sheet)?;
        if let Some(read) = self.edit_reads().and_then(|reads| reads.project.as_ref()) {
            return Ok(read
                .with_live_sheets(|path| self.engines.get(path).map(|engine| engine.document())));
        }
        let fold = fold_of(Some(project));
        let (pages, root) = (
            project_pages(Some(project)),
            resolve_netlist_root_for(self, sheet),
        );
        if self.project_in_memory(&pages, &root, fold) {
            return Ok(assemble_project_sheets_quiet(self, &pages, &root, fold));
        }
        // `run_operands` reads the project and runs the command again.
        self.agent_edits.project_wanted.set(true);
        Err(NOT_READ.to_string())
    }

    /// Refuse to join `sheet` with the other sheets of its project while they
    /// are not of one state (#4445): what was read for the edit, else the open
    /// sheets.
    fn refuse_two_states(&self, sheet: &Path) -> Result<(), String> {
        let is_of_one_state = match self.edit_reads() {
            // A window's read keeps no state: it compares the revisions.
            Some(reads) => (reads.taken.as_ref()).is_none_or(|taken| taken.still_holds(self)),
            None => {
                let read = self.whole_read_of(sheet, ProjectReads::Sheets);
                self.whole_read_settled(&read) == Some(Settled::Yes)
            }
        };
        self.settled_or_refused(is_of_one_state)
    }

    /// Refuse an edit that puts what a file holds on `sheet` while that is
    /// being read again or is of the branch before a switch (#4445).
    pub(crate) fn refuse_sheet_behind(&self, sheet: &Path) -> Result<(), String> {
        let settled = self.whole_read_settled(&WholeRead::of_document(sheet));
        self.settled_or_refused(settled == Some(Settled::Yes))
    }

    fn settled_or_refused(&self, is_settled: bool) -> Result<(), String> {
        if is_settled {
            return Ok(());
        }
        // `run_operands` waits, or gives the reason in its own words.
        self.agent_edits.is_unsettled.set(true);
        Err(NOT_READ.to_string())
    }

    /// Whether every sheet the project walk from `root` and `pages` reaches is
    /// open, so assembling the project reads no file.
    pub(crate) fn project_in_memory(&self, pages: &[PathBuf], root: &Path, fold: CaseFold) -> bool {
        let mut queue: Vec<PathBuf> = pages.to_vec();
        queue.push(root.to_path_buf());
        let mut visited: HashSet<String> = HashSet::new();
        while let Some(path) = queue.pop() {
            if !visited.insert(path_key_with(&path, fold)) {
                continue;
            }
            let Some(engine) = self.engines.get(&path) else {
                return false;
            };
            let dir = path.parent().unwrap_or_else(|| Path::new(""));
            queue.extend(
                engine
                    .document()
                    .child_sheets
                    .iter()
                    .filter_map(|c| resolve_child_reference_quiet(dir, &c.filename).ok()),
            );
        }
        true
    }

    /// The sheets the dialog read for the rooms an edit makes (#2987); `None`
    /// when no dialog handed them over.
    pub(crate) fn prefetched_room_sheets(&self) -> Option<RoomSheets> {
        self.edit_reads()?.room_sheets.clone()
    }

    /// For a loose target, what its sheet symbols' files place, as read.
    pub(crate) fn prefetched_subtree(&self) -> Option<&ProjectSheetSet> {
        self.edit_reads()?.subtree.as_ref()
    }

    /// The prefetched read of `key`.
    pub(crate) fn prefetched_part(&self, key: &PartKey) -> Result<ResolvedPlacement, String> {
        match self.edit_reads().and_then(|reads| reads.parts.get(key)) {
            Some(read) => read.clone(),
            None => Err(NOT_READ.to_string()),
        }
    }

    /// The sheet at `path` for an edit: open, else the prefetched file.
    pub(crate) fn prefetched_sheet(&self, path: &Path) -> Result<Option<SchematicSheet>, String> {
        if let Some(engine) = self.engines.get(path) {
            return Ok(Some(engine.document().clone()));
        }
        match (self.edit_reads()).and_then(|reads| reads.children.get(path)) {
            Some(read) => read.clone(),
            None => Err(NOT_READ.to_string()),
        }
    }

    /// [`Self::prefetched_sheet`] for the file of a design block, which may
    /// have any name.
    pub(crate) fn prefetched_block(&self, path: &Path) -> Result<Option<SchematicSheet>, String> {
        if let Some(engine) = self.engines.get(path) {
            return Ok(Some(engine.document().clone()));
        }
        match (self.edit_reads()).and_then(|reads| reads.blocks.get(path)) {
            Some(read) => read.clone(),
            None => Err(NOT_READ.to_string()),
        }
    }

    /// [`Self::prefetched_sheet`] of the child at `path`, for an edit that
    /// compares it with the sheet `parent`.
    pub(crate) fn prefetched_child(
        &self,
        parent: &Path,
        path: &Path,
    ) -> Result<Option<SchematicSheet>, String> {
        self.refuse_two_states(parent)?;
        self.prefetched_sheet(path)
    }

    /// The file the snippet at `entry` (its entry path) is placed from
    /// (#3756), as the edit's reads found it; `None` when they did not.
    pub(crate) fn prefetched_snippet_file(&self, entry: &Path) -> Option<&PathBuf> {
        self.edit_reads()?.snippet_files.get(entry)
    }

    /// The library footprint at `address` an edit swaps in or assigns, as
    /// read (#2937).
    pub(crate) fn prefetched_footprint(&self, address: &PrimitiveRef) -> Result<Footprint, String> {
        match (self.edit_reads()).and_then(|reads| reads.footprints.get(address)) {
            Some(read) => read.clone(),
            None => Err(NOT_READ.to_string()),
        }
    }

    /// The text file at `path` an edit imports, as read.
    pub(crate) fn prefetched_text(&self, path: &Path) -> Result<String, String> {
        match self.edit_reads().and_then(|reads| reads.texts.get(path)) {
            Some(read) => read.clone(),
            None => Err(NOT_READ.to_string()),
        }
    }

    /// The image file at `path` an edit places, as read and checked, or the
    /// typed reason it is none, which the shell words.
    pub(crate) fn prefetched_image(
        &self,
        path: &Path,
    ) -> Result<Result<Arc<PickedImage>, &ImageReadError>, String> {
        match self.edit_reads().and_then(|reads| reads.images.get(path)) {
            Some(read) => Ok(read.as_ref().map(Arc::clone)),
            None => Err(NOT_READ.to_string()),
        }
    }

    /// Whether `path` leaves its project folder through a link, as read.
    pub(crate) fn prefetched_escape(&self, path: &Path) -> Result<bool, String> {
        self.edit_reads()
            .and_then(|reads| reads.escapes.get(path).copied())
            .ok_or_else(|| NOT_READ.to_string())
    }
}

//! The project's BOM for `parts_state` and `bom_cost` (#2339), built off the
//! UI thread as the BOM export builds it: every sheet of the project (open
//! ones from memory, closed ones from disk) joined, and the BOM made over
//! them (`app::project_bom`). Unpriced: the requirement prices it at its own
//! build quantity. The per-part list also holds the parts not fitted, and is
//! built again for each variant a Part lifecycle requirement names (#2686).

use std::path::{Path, PathBuf};

use signex_output::bom::board_left_out;
use signex_types::pcb::PcbBoard;

use crate::app::Signex;
use crate::app::project_bom::{BomPlan, Boms};
use crate::app::project_sheets::{
    OpenSheets, assemble_project_sheets_guarded_from, open_sheets_snapshot, project_pages,
};
use crate::app::state::LoadedProject;
use crate::app::state::scope::CaseFold;

/// What building the BOM needs, captured from memory. Also the BOM of a
/// generated design report (`app::notebook_generate`).
pub(crate) struct BomInputs {
    open: OpenSheets,
    pages: Vec<PathBuf>,
    fold: CaseFold,
    plan: BomPlan,
}

impl Signex {
    pub(crate) fn requirements_bom_inputs(&self, project: &LoadedProject) -> BomInputs {
        let names = self.library.drift.names.clone();
        BomInputs {
            open: open_sheets_snapshot(&self.document_state),
            pages: project_pages(Some(project)),
            fold: crate::app::state::project_case::fold_of(Some(project)),
            plan: BomPlan::of(&self.document_state, project, names),
        }
    }
}

impl BomInputs {
    /// The BOM of `variant` (`None`: the base design) instead of the
    /// project's active one (`query_bom variant=`, #2938; a generated design
    /// report's variant, #2945).
    pub(crate) fn for_variant(self, variant: Option<String>) -> Self {
        Self {
            plan: self.plan.for_variant(variant),
            ..self
        }
    }
}

/// Build the BOM. Blocking: reads closed sheets, within `confine` when
/// given. A sheet that could not be read is named in the warnings; refused
/// when the project has no root sheet or it could not be read.
pub(crate) fn project_boms(
    inputs: BomInputs,
    board: Option<&PcbBoard>,
    confine: Option<&Path>,
) -> Result<Boms, String> {
    let root = inputs.plan.root()?;
    let guard = |path: &Path| {
        confine.map_or(Ok(()), |dir| {
            crate::app::document_ids::confined_read(dir, path)
                .map_err(|why| format!("is not read: {why}"))
        })
    };
    let set = assemble_project_sheets_guarded_from(
        &inputs.open,
        &inputs.pages,
        root,
        inputs.fold,
        &guard,
    );
    let left_out = board.map(board_left_out).unwrap_or_default();
    inputs.plan.boms(&set, left_out)
}

//! `import_graphics path=<.dxf> at=x,y` (#1667): the lines, circles, arcs and
//! polylines of a DXF file placed as sheet drawings, in the project's shape
//! line width. The file was read before the command ran
//! (`command/edit_reads.rs`). The anchor is the grid-snapped centre of the
//! content, as the cursor of File ▸ Import Graphics holds it; the picker
//! (`handlers/placement_extras/import_graphics.rs`) makes its copy with the
//! same [`imported_copy`].

use std::path::Path;

use serde_json::json;
use signex_engine::CopiedSelection;
use signex_i18n_ids::{Translatable, ids};
use signex_types::object_id::IdSource;
use signex_types::schematic::SchDrawing;

use super::edit_sheet::plan_on_edit_sheet;
use super::{
    AskedAs, CommandCall, CommandPlan, PlanRefusal, RunShown, SheetAnswer, SheetPlan, path_operand,
};
use crate::app::core::event::{Notice, NoticeLevel};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;

/// The drawings of the file `path` as a copy anchored at their centre on a
/// grid of `grid_mm`, or why there are none to place.
pub(crate) fn imported_copy(
    path: &Path,
    drawings: Vec<SchDrawing>,
    grid_mm: f64,
    ids: &mut dyn IdSource,
) -> Result<CopiedSelection, String> {
    CopiedSelection::from_drawings(drawings, grid_mm, ids)
        .map_err(|error| format!("{} could not be placed ({error})", path.display()))?
        .ok_or_else(|| format!("{} holds nothing to place", path.display()))
}

/// What is said of the entities of `path` an import does not read; `None`
/// when it read them all.
pub(crate) fn skipped_notice(path: &Path, skipped: usize) -> Option<Notice> {
    (skipped > 0).then(|| {
        let line = Translatable::new(ids::NOTICE_IMPORT_GRAPHICS_SKIPPED)
            .arg("count", skipped.to_string())
            .arg("file", path.display().to_string());
        Notice::new(NoticeLevel::Info, line)
    })
}

impl DocumentState {
    pub(super) fn plan_import_graphics(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(call, operands, |sheet| {
            let path = path_operand(operands)?;
            let at = self.grid_point(call, sheet, operands, "at")?;
            let dxf = self.prefetched_text(path)?;
            let width_mm = self.schematic_defaults_for(sheet).shape_stroke_mm(0.0);
            let graphics = signex_engine::drawings_from_dxf(&dxf, width_mm, &mut &call.ids)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            let skipped = graphics.skipped;
            let copied = imported_copy(path, graphics.drawings, call.view_grid_mm, &mut &call.ids)?;
            let commands = (copied.payload)
                .place_commands(at, &mut &call.ids)
                .map_err(|error| format!("It could not be placed: {error}"))?;
            Ok(SheetPlan {
                sheet: sheet.to_path_buf(),
                commands,
                answer: SheetAnswer::Planned(json!({
                    "placed": copied.payload.item_count(),
                    "skipped": skipped,
                })),
                shown: RunShown::PLACED_BATCH_FONTS_CHECKED,
                asked: AskedAs::Operands,
                notices: skipped_notice(path, skipped).into_iter().collect(),
            })
        })
    }
}

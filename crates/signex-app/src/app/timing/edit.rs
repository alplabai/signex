//! One edit of a placed timing diagram (#3522 W5): its source, scale, turn,
//! name or place, as one `UpdateSchDrawing` and one undo step. A Properties
//! row, the scale grip and a committed draft all end here. The core plans it
//! as it plans `set_timing_diagram` (`state/commands/timing_diagrams.rs`).

use std::path::Path;

use uuid::Uuid;

use crate::app::Signex;
use crate::app::core::schematic::timing_diagrams::TimingEdit;
use crate::app::handlers::dock::row_edit::row_edit_reporting;

impl Signex {
    /// Apply `edit` to the diagram `id` on `sheet`, the sheet edits go to, as
    /// one undo step. A lock or a read-only sheet refuses it with the reason.
    pub(crate) fn edit_timing_diagram(
        &mut self,
        sheet: &Path,
        id: Uuid,
        edit: &TimingEdit,
    ) -> Result<(), String> {
        edit_timing_diagram(self, sheet, id, edit)
    }
}

fn edit_timing_diagram(
    app: &mut Signex,
    sheet: &Path,
    id: Uuid,
    edit: &TimingEdit,
) -> Result<(), String> {
    let plan = app.document_state.plan_timing_edit(sheet, id, edit)?;
    row_edit_reporting(app, plan.shown, plan.commands).map(|_| ())
}

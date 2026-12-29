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
    /// The text em diagrams on `sheet` are drawn with at 100 %.
    pub(crate) fn timing_text_mm(&self, sheet: &Path) -> f64 {
        self.document_state.timing_text_mm(sheet)
    }

    /// Apply `edit` to the diagram `id` on the sheet the edit targets (the
    /// named document, else the active sheet) as one undo step. A lock or a
    /// read-only sheet refuses it with the reason.
    pub(crate) fn edit_timing_diagram(
        &mut self,
        id: Uuid,
        edit: &TimingEdit,
    ) -> Result<(), String> {
        edit_timing_diagram(self, id, edit)
    }
}

fn edit_timing_diagram(app: &mut Signex, id: Uuid, edit: &TimingEdit) -> Result<(), String> {
    let state = &app.document_state;
    let sheet = state.edit_path().ok_or("no schematic is open")?;
    let plan = state.plan_timing_edit(sheet, id, edit)?;
    row_edit_reporting(app, plan.shown, plan.commands).map(|_| ())
}

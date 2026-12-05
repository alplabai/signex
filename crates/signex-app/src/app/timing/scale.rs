//! The scale grip's drop (#3522, mockup #m231): one `UpdateSchDrawing` with
//! the new scale, one undo step, as the image handles drop (`images/edit.rs`).
//! A locked diagram, or a scale the drag left as it was, sends nothing.

use signex_types::schematic::{
    SchDrawing, SchTimingDiagram, TIMING_SCALE_MAX_PERCENT, TIMING_SCALE_MIN_PERCENT,
};
use uuid::Uuid;

use crate::app::Signex;
use crate::app::mutation_gateway::MutationOutcome;

/// The diagram `id` on `sheet`.
pub(crate) fn timing_diagram_in(
    sheet: &signex_types::schematic::SchematicSheet,
    id: Uuid,
) -> Option<&SchTimingDiagram> {
    sheet.timing_diagrams().find(|diagram| diagram.uuid == id)
}

impl Signex {
    /// The scale grip dropped the diagram `id` at `scale_percent`: one edit,
    /// clamped to the scale range; a refusal is said in Messages.
    pub(super) fn timing_scale_dropped(&mut self, id: Uuid, scale_percent: u16) {
        if let Err(reason) = self.set_timing_scale(id, scale_percent) {
            crate::diagnostics::log_warning(reason);
        }
    }

    fn set_timing_scale(&mut self, id: Uuid, scale_percent: u16) -> Result<(), String> {
        let engine = self
            .document_state
            .edit_engine()
            .ok_or("no schematic is open")?;
        let diagram = timing_diagram_in(engine.document(), id)
            .ok_or_else(|| format!("no timing diagram {id} on this sheet"))?;
        let scale = scale_percent.clamp(TIMING_SCALE_MIN_PERCENT, TIMING_SCALE_MAX_PERCENT);
        if diagram.scale_percent == scale {
            return Ok(());
        }
        let command = signex_engine::Command::UpdateSchDrawing {
            drawing: SchDrawing::TimingDiagram(SchTimingDiagram {
                scale_percent: scale,
                ..diagram.clone()
            }),
        };
        if let Some(reason) = engine.lock_refusal(&command) {
            return Err(reason);
        }
        let (outcome, reason) = self.apply_engine_commands_reporting(vec![command], true, true);
        match outcome {
            MutationOutcome::Changed | MutationOutcome::Unchanged => Ok(()),
            MutationOutcome::Failed => {
                Err(reason.unwrap_or_else(|| "the engine refused the edit".to_string()))
            }
        }
    }
}

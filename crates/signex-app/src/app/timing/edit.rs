//! One edit of a placed timing diagram (#3522 W5): its source, scale, turn,
//! name or place, as one `UpdateSchDrawing` and one undo step. The stored
//! size comes from the source the edit ends with, in the same command, so
//! the hit test and the selection box are the drawing's box (plan R6); a
//! source that does not read keeps the size of its last good drawing,
//! which the canvas shows greyed. Properties, `set_timing_diagram` and a
//! committed draft all end here.

use std::path::Path;

use serde_json::{Value, json};
use signex_engine::Command;
use signex_types::schematic::{
    Point, SchDrawing, SchTimingDiagram, TIMING_SCALE_MAX_PERCENT, TIMING_SCALE_MIN_PERCENT,
};
use uuid::Uuid;

use super::scale::timing_diagram_in;
use crate::app::Signex;
use crate::app::mutation_gateway::MutationOutcome;
use crate::panels::TimingFacts;

/// What one edit sets; `None` leaves a field as it is.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TimingEdit {
    pub source: Option<String>,
    pub scale_percent: Option<u16>,
    /// Quarter turns clockwise, 0 to 3; the top-left corner stays put.
    pub rotation: Option<u8>,
    /// Empty is unnamed.
    pub name: Option<String>,
    pub position: Option<Point>,
}

impl TimingEdit {
    /// Whether it sets nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// `diagram` with `edit` applied, its size that of the source it ends with
/// drawn with the text em `text_mm`.
#[must_use]
pub fn edited(diagram: &SchTimingDiagram, edit: &TimingEdit, text_mm: f64) -> SchTimingDiagram {
    let mut next = diagram.clone();
    if let Some(source) = &edit.source {
        next.source.clone_from(source);
    }
    if let Some(scale) = edit.scale_percent {
        next.scale_percent = scale.clamp(TIMING_SCALE_MIN_PERCENT, TIMING_SCALE_MAX_PERCENT);
    }
    if let Some(rotation) = edit.rotation {
        next.rotation = rotation % 4;
    }
    if let Some(name) = &edit.name {
        next.name = name.trim().to_string();
    }
    if let Some(position) = edit.position {
        next.position = position;
    }
    next.size_mm = signex_output::timing::timing_frame_mm(&next, text_mm);
    next
}

/// What an edit or a placement answers: the diagram as it stands.
#[must_use]
pub fn timing_answer(diagram: &SchTimingDiagram, changed: bool) -> Value {
    let facts = TimingFacts::of(&diagram.source);
    let mut answer = json!({
        "id": diagram.uuid.to_string(),
        "changed": changed,
        "name": diagram.name,
        "position": [diagram.position.x, diagram.position.y],
        "rotation": u16::from(diagram.rotation % 4) * 90,
        "scale": diagram.scale_percent,
        "size": diagram.size_mm,
        "lanes": facts.lanes,
    });
    if let Some((_, _, message)) = facts.error {
        answer["error"] = json!(message);
    }
    answer
}

impl Signex {
    /// The text em diagrams on `sheet` are drawn with at 100 %.
    pub(crate) fn timing_text_mm(&self, sheet: &Path) -> f64 {
        timing_text_mm(self, sheet)
    }

    /// Apply `edit` to the diagram `id` on the sheet the edit targets (the
    /// named document, else the active sheet) as one undo step. A lock or a
    /// read-only sheet refuses it with the reason.
    pub(crate) fn edit_timing_diagram(
        &mut self,
        id: Uuid,
        edit: &TimingEdit,
    ) -> Result<Value, String> {
        edit_timing_diagram(self, id, edit)
    }
}

fn timing_text_mm(app: &Signex, sheet: &Path) -> f64 {
    app.document_state
        .schematic_defaults_for(sheet)
        .placed_text_mm()
}

fn edit_timing_diagram(app: &mut Signex, id: Uuid, edit: &TimingEdit) -> Result<Value, String> {
    let path = (app.document_state.edit_path())
        .map(Path::to_path_buf)
        .ok_or("no schematic is open")?;
    let engine = (app.document_state.engines.get(&path)).ok_or("no schematic is open")?;
    let diagram = timing_diagram_in(engine.document(), id)
        .ok_or_else(|| format!("no timing diagram {id} on this sheet"))?;
    let next = edited(diagram, edit, app.timing_text_mm(&path));
    if next == *diagram {
        return Ok(timing_answer(&next, false));
    }
    let command = Command::UpdateSchDrawing {
        drawing: SchDrawing::TimingDiagram(next.clone()),
    };
    if let Some(reason) = engine.lock_refusal(&command) {
        return Err(reason);
    }
    let (outcome, reason) = app.apply_engine_commands_reporting(vec![command], true, true);
    match outcome {
        MutationOutcome::Changed => Ok(timing_answer(&next, true)),
        MutationOutcome::Unchanged => Ok(timing_answer(&next, false)),
        MutationOutcome::Failed => {
            Err(reason.unwrap_or_else(|| "the engine refused the edit".to_string()))
        }
    }
}

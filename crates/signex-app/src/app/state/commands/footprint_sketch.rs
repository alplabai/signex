//! `footprint_sketch_move` (#3720): one drag tick on a sketch Point or Line
//! of the footprint `document` names, planned. The shell gives the tick to
//! the footprint editor and keeps who owes its solve
//! (`app/agent/owed_solve.rs`).

use std::path::{Path, PathBuf};

use signex_sketch::entity::EntityKind;
use signex_sketch::id::SketchEntityId;

use super::footprint_pads::footprint_of;
use super::{CommandCall, CommandPlan, PlanRefusal, named};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::DocumentState;
use crate::app::state::queries::text;

/// A drag tick on the sketch of an open footprint.
#[derive(Debug)]
pub(crate) struct SketchMovePlan {
    pub(crate) footprint: PathBuf,
    pub(crate) entity: SketchEntityId,
    pub(crate) dragged: Dragged,
    /// The offset in mm.
    pub(crate) by: (f64, f64),
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Dragged {
    Point,
    /// Moves by both its ends.
    Line,
}

impl DocumentState {
    /// `footprint_sketch_move document=<footprint> entity=<id> by=dx,dy`.
    pub(super) fn plan_footprint_sketch_move(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let footprint = footprint_of(named(call)?)?;
        match sketch_move(self, &footprint, operands) {
            Ok((entity, dragged, by)) => Ok(CommandPlan::SketchMove(SketchMovePlan {
                footprint,
                entity,
                dragged,
                by,
            })),
            Err(reason) => Err(PlanRefusal::OnEditor {
                path: footprint,
                reason: Box::new(PlanRefusal::Text(reason)),
            }),
        }
    }
}

type SketchMove = (SketchEntityId, Dragged, (f64, f64));

fn sketch_move(
    docs: &DocumentState,
    footprint: &Path,
    operands: &OperandValues,
) -> Result<SketchMove, String> {
    let entity = text(operands, "entity").ok_or("the operand `entity` is needed")?;
    let Some(OperandValue::Point(dx, dy)) = operands.get("by") else {
        return Err("`by` is the offset dx,dy in mm".to_string());
    };
    let (id, dragged) = dragged_entity(docs, footprint, entity)?;
    Ok((id, dragged, (*dx, *dy)))
}

/// The Point or Line `entity` names in the sketch of the open footprint at
/// `path`.
fn dragged_entity(
    docs: &DocumentState,
    path: &Path,
    entity: &str,
) -> Result<(SketchEntityId, Dragged), String> {
    let editor = (docs.footprint_editors.get(path)).ok_or("the footprint is not open")?;
    let id = uuid::Uuid::parse_str(entity.trim())
        .map(SketchEntityId)
        .map_err(|_| "`entity` is the id of a sketch Point or Line".to_string())?;
    let sketch = (editor.primitive().sketch.as_ref()).ok_or("the footprint has no sketch")?;
    let found = (sketch.entities.iter().find(|e| e.id == id))
        .ok_or_else(|| format!("the footprint's sketch has no entity {id}"))?;
    match found.kind {
        EntityKind::Point { .. } => Ok((id, Dragged::Point)),
        EntityKind::Line { .. } => Ok((id, Dragged::Line)),
        _ => Err(format!(
            "entity {id} is not a Point or a Line; only those are dragged"
        )),
    }
}

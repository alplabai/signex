//! `footprint_sketch_move` (SS-0b part 4, #3720): the sketch drag as a
//! command. One drag tick on the sketch Point or Line `entity` of the
//! footprint `document` names, by `by` (dx, dy) mm, through the editor's own
//! message, so it is the canvas tick's edit and undo step. The solve it owes
//! runs after it, and is owed work: it meets admission again before it
//! counts, and a denial takes the move back (ADR-0008 D9). An agent's
//! request and a headless run wait for that solve.

use std::path::Path;

use iced::Task;
use signex_sketch::entity::EntityKind;
use signex_sketch::id::SketchEntityId;

use super::footprint_pad_operands::{named_footprint, send};
use super::operand_handlers::refused;
use super::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use crate::library::messages::FootprintEditorMsg;

type Ran = (CommandOutcome, Task<Message>);

/// The drag tick that moves `entity` of the open footprint at `path` by
/// (`dx`, `dy`): a Point moves, a Line moves by both its ends.
fn move_tick(
    app: &Signex,
    path: &Path,
    entity: &str,
    (dx, dy): (f64, f64),
) -> Result<FootprintEditorMsg, String> {
    let editor =
        (app.document_state.footprint_editors.get(path)).ok_or("the footprint is not open")?;
    let id = uuid::Uuid::parse_str(entity.trim())
        .map(SketchEntityId)
        .map_err(|_| "`entity` is the id of a sketch Point or Line".to_string())?;
    let sketch = (editor.primitive().sketch.as_ref()).ok_or("the footprint has no sketch")?;
    let found = (sketch.entities.iter().find(|e| e.id == id))
        .ok_or_else(|| format!("the footprint's sketch has no entity {id}"))?;
    match found.kind {
        EntityKind::Point { .. } => Ok(FootprintEditorMsg::SketchMovePoint { id, dx, dy }),
        EntityKind::Line { .. } => Ok(FootprintEditorMsg::SketchMoveLine { id, dx, dy }),
        _ => Err(format!(
            "entity {id} is not a Point or a Line; only those are dragged"
        )),
    }
}

/// `footprint_sketch_move document=<footprint> entity=<id> by=dx,dy`.
pub(super) fn footprint_sketch_move(app: &mut Signex, args: &CommandArgs) -> Ran {
    let path = match named_footprint(app, args) {
        Ok(path) => path,
        Err(reason) => return refused(reason),
    };
    let Some(OperandValue::Text(entity)) = args.operand("entity") else {
        return refused("the operand `entity` is needed");
    };
    let Some(OperandValue::Point(dx, dy)) = args.operand("by") else {
        return refused("`by` is the offset dx,dy in mm");
    };
    let tick = match move_tick(app, &path, entity, (*dx, *dy)) {
        Ok(tick) => tick,
        Err(reason) => return refused(reason),
    };
    let owner = app.owed_solve_owner();
    let task = send(app, &path, tick);
    let command = AppCommandId::new("footprint_sketch_move").expect("a catalog id");
    let outcome = app.owe_sketch_solve(&path, (&command, args), owner);
    (outcome, task)
}

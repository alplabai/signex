//! `footprint_sketch_move` (SS-0b part 4, #3720): the sketch drag as a
//! command. One drag tick on the sketch Point or Line `entity` of the
//! footprint `document` names, by `by` (dx, dy) mm, through the editor's own
//! message, so it is the canvas tick's edit and undo step. The solve it owes
//! runs after it, and is owed work: it meets admission again before it
//! counts, and a denial takes the move back (ADR-0008 D9). An agent's
//! request and a headless run wait for that solve.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_i18n::ids;
use signex_sketch::entity::EntityKind;
use signex_sketch::id::SketchEntityId;

use super::footprint_pad_operands::{named_footprint, send};
use super::operand_handlers::refused;
use super::{CommandArgs, OperandValue};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use crate::library::messages::{FootprintEditorMsg, LibraryMessage, PrimitiveEdit};

use super::Ran;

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
    // A held footprint (#3076) would drop the tick, and the move would read
    // as run.
    if let Some(reason) = app.editor_edit_refusal(&path) {
        return refused(reason);
    }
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

impl Signex {
    /// A board sketch's canvas drag tick is the editor message it was before
    /// #3720, since no catalog command names a board sketch; any other
    /// message is left as it is.
    pub(crate) fn board_sketch_tick_as_edit(&self, msg: LibraryMessage) -> LibraryMessage {
        board_sketch_tick_as_edit(self, msg)
    }

    /// A sketch drag tick from a footprint tab's canvas: it runs
    /// `footprint_sketch_move`, as the palette, CLI and agent do.
    pub(crate) fn handle_sketch_drag_ticked(
        &mut self,
        path: PathBuf,
        tick: FootprintEditorMsg,
    ) -> Task<Message> {
        handle_sketch_drag_ticked(self, path, tick)
    }
}

fn board_sketch_tick_as_edit(app: &Signex, msg: LibraryMessage) -> LibraryMessage {
    match msg {
        LibraryMessage::SketchDragTicked { path, tick } if app.board_sketch_takes(&path, &tick) => {
            LibraryMessage::PrimitiveEditorEvent {
                path,
                msg: PrimitiveEdit::Footprint(tick),
            }
        }
        msg => msg,
    }
}

fn handle_sketch_drag_ticked(
    app: &mut Signex,
    path: PathBuf,
    tick: FootprintEditorMsg,
) -> Task<Message> {
    let (id, dx, dy) = match tick {
        FootprintEditorMsg::SketchMovePoint { id, dx, dy }
        | FootprintEditorMsg::SketchMoveLine { id, dx, dy } => (id, dx, dy),
        // Only a move tick comes as one; any other is its editor message.
        tick => {
            let msg = PrimitiveEdit::Footprint(tick);
            let edit = LibraryMessage::PrimitiveEditorEvent { path, msg };
            return Task::done(Message::Library(edit));
        }
    };
    let command = AppCommandId::new("footprint_sketch_move").expect("a catalog id");
    let operands = [
        format!("document={}", path.display()),
        format!("entity={}", id.0),
        format!("by={dx},{dy}"),
    ];
    let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
    match CommandArgs::parse_operands(&command, &operands) {
        Ok(args) => app.run_window_drag_tick(&command, &args),
        Err(error) => {
            let line = app.ui_state.i18n.message_plain(
                ids::COMMAND_NEEDS_SKETCH_DRAG_NOT_RUN,
                &[
                    ("document", path.display().to_string().into()),
                    ("reason", error.reason().into()),
                ],
            );
            crate::diagnostics::log_warning(line);
            Task::none()
        }
    }
}

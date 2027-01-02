//! The run of `footprint_sketch_move` (SS-0b part 4, #3720): the sketch drag
//! as a command, planned in the core
//! (`state/commands/footprint_sketch.rs`). The tick goes through the
//! editor's own message, so it is the canvas tick's edit and undo step. The
//! solve it owes runs after it, and is owed work: it meets admission again
//! before it counts, and a denial takes the move back (ADR-0008 D9). An
//! agent's request and a headless run wait for that solve.

use std::path::PathBuf;

use iced::Task;
use signex_i18n::ids;

use super::CommandArgs;
use super::footprint_pad_operands::send;
use crate::app::state::commands::{Dragged, PlanRefusal, SketchMovePlan};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use crate::library::messages::{FootprintEditorMsg, LibraryMessage, PrimitiveEdit};

use super::Ran;

/// Run the planned tick of `command`, and let its issuer own the solve it
/// owes.
pub(super) fn run_sketch_move(
    app: &mut Signex,
    (command, args): (&AppCommandId, &CommandArgs),
    plan: SketchMovePlan,
) -> Result<Ran, PlanRefusal> {
    let SketchMovePlan {
        footprint,
        entity: id,
        dragged,
        by: (dx, dy),
    } = plan;
    // A held footprint (#3076) would drop the tick, and the move would read
    // as run.
    if let Some(reason) = app.editor_edit_refusal(&footprint) {
        return Err(PlanRefusal::Text(reason));
    }
    let tick = match dragged {
        Dragged::Point => FootprintEditorMsg::SketchMovePoint { id, dx, dy },
        Dragged::Line => FootprintEditorMsg::SketchMoveLine { id, dx, dy },
    };
    let owner = app.owed_solve_owner();
    let task = send(app, &footprint, tick);
    let outcome = app.owe_sketch_solve(&footprint, (command, args), owner);
    Ok((outcome, task))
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
    match app.parse_operands(&command, &operands) {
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

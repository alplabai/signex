//! The drawing order (#1583) from its operands (#2326 slice 6.P2b): the
//! drawings `ids` names, by uuid, on the `document` named, never the
//! person's selection. A menu row, key or the palette fills both in from the
//! document in view and its selection and runs these handlers
//! (`command::translator`), so each id has one behaviour on every surface.
//! `delete_selection` is planned by the core (`state/commands/selection.rs`).

use std::path::Path;

use iced::Task;
use serde_json::json;
use signex_engine::{Command, DrawingArrange};

use super::document_operands::named_sheet;
use super::operand_handlers::refused;
use super::{CommandArgs, CommandOutcome, Planned, Ran, RunShown, run_click};
use crate::app::Signex;
use crate::app::state::commands::selection::unknown_on_sheet;

/// `bring_drawings_forward document=.. ids=<drawings>`.
pub(super) fn bring_drawings_forward(app: &mut Signex, args: &CommandArgs) -> Ran {
    arrange(app, args, DrawingArrange::Forward)
}

/// `bring_drawings_to_front document=.. ids=<drawings>`.
pub(super) fn bring_drawings_to_front(app: &mut Signex, args: &CommandArgs) -> Ran {
    arrange(app, args, DrawingArrange::ToFront)
}

/// `send_drawings_backward document=.. ids=<drawings>`.
pub(super) fn send_drawings_backward(app: &mut Signex, args: &CommandArgs) -> Ran {
    arrange(app, args, DrawingArrange::Backward)
}

/// `send_drawings_to_back document=.. ids=<drawings>`.
pub(super) fn send_drawings_to_back(app: &mut Signex, args: &CommandArgs) -> Ran {
    arrange(app, args, DrawingArrange::ToBack)
}

/// Move the drawings `ids` names on the named sheet per `how`, as one undo
/// step; a uuid that is no drawing of the sheet refuses the whole command.
fn arrange(app: &mut Signex, args: &CommandArgs, how: DrawingArrange) -> Ran {
    let path = match named_sheet(app, args, "the drawing order") {
        Ok(path) => path,
        Err(reason) => return refused(reason),
    };
    let targets = args.targets("ids").unwrap_or_default().to_vec();
    let unknown = app.document_state.engines.get(&path).and_then(|engine| {
        let drawings = &engine.document().drawings;
        (targets.iter().copied()).find(|id| !drawings.iter().any(|d| d.uuid() == *id))
    });
    if let Some(id) = unknown {
        let reason = unknown_on_sheet(id);
        return (CommandOutcome::Disabled { reason }, Task::none());
    }
    let planned = Planned {
        commands: vec![Command::ArrangeDrawings {
            ids: targets.clone(),
            arrange: how,
        }],
        kept: (),
        step: None,
    };
    // The menu row's flags: the selection overlay is kept.
    let shown = RunShown::ONE_EDIT_OVERLAY_KEPT;
    match on_sheet(app, &path, |app| run_click(app, shown, planned)) {
        Ok(landed) => {
            let answer = json!({ "document": path, "ids": targets, "changed": landed.changed });
            (CommandOutcome::Answered(answer), Task::none())
        }
        Err(reason) => refused(reason),
    }
}

/// Run `edit` on the sheet at `path`. The sheet edits already go to (the
/// active one, or an agent's target) is edited as it is, so a person's run
/// refreshes the canvas as the menu row always has; another is made the
/// edit target for the run.
fn on_sheet<T>(app: &mut Signex, path: &Path, edit: impl FnOnce(&mut Signex) -> T) -> T {
    if app.document_state.edit_path() == Some(path) {
        edit(app)
    } else {
        app.on_edit_target(path, edit)
    }
}

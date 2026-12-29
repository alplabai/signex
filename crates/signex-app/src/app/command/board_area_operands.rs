//! The area tools from their operands (#2470) that still run in the shell:
//! `place_board_fill`, `place_board_region` and `place_board_keepout` on the
//! board `document` names, on the `layer` named, over the outline named
//! (`start` and `end` for a Fill, `corners` for the others, in mm from the
//! board origin with Y up), and for a copper area on the board net `net`.
//! Each adds the zone the tool's click adds for that outline, without the
//! person's form, as one board undo step, and answers with it as JSON. The
//! zone and the answer are the core's (`state/commands/board_areas.rs`),
//! where the pour and its cutout plan.

use iced::Task;
use signex_engine::pcb::draw;
use signex_i18n::t;

use super::{CommandArgs, CommandOutcome, Ran};
use crate::app::Signex;
use crate::app::engine_ids::next_app_id;
use crate::app::pcb_tools::BoardPlaceTool;
use crate::app::state::commands::board_areas::{area_answer, new_zone};
use crate::app::state::pcb_edit::CheckedStep;

fn refused(reason: impl Into<String>) -> Ran {
    let reason = signex_i18n::Translatable::new(signex_i18n::ids::PCB_AREA_COMMAND_REFUSED)
        .arg("why", reason.into());
    (CommandOutcome::Disabled { reason }, Task::none())
}

/// Add the area `tool` makes from `args` to the board `document` names, as
/// one undo step labelled with the tool's name.
fn place_area(app: &mut Signex, args: &CommandArgs, tool: BoardPlaceTool) -> Ran {
    let Some(kind) = tool.area_kind() else {
        return refused("not an area tool");
    };
    let path = match app.editable_named_board(args) {
        Ok(path) => path,
        Err(reason) => return refused(reason),
    };
    let Some(engine) = app.document_state.board_engine(&path) else {
        return refused("the board is not open");
    };
    let revision = engine.revision();
    let id = next_app_id();
    let zone = match new_zone(engine.board(), kind, &args.operands.values, id) {
        Ok(zone) => zone,
        Err(reason) => return refused(reason),
    };
    let label = t!(app.ui_state.i18n, tool.name()).into_string();
    let step = CheckedStep {
        label: &label,
        expected_revision: revision,
    };
    if let Err(error) = app.execute_board_commands(&path, vec![draw::place_zone(zone)], Some(step))
    {
        return refused(error.to_string());
    }
    let docs = &app.document_state;
    let Some(engine) = docs.board_engine(&path) else {
        return refused("the board is not open");
    };
    let setup = docs.drc_setup(docs.board_project(&path, None));
    let answer = area_answer(&path, engine, &setup, kind, id);
    (CommandOutcome::Answered(answer), Task::none())
}

/// `place_board_fill document=<board> layer=<copper> start=x,y end=x,y
/// [net=..]`.
pub(super) fn place_fill(app: &mut Signex, args: &CommandArgs) -> Ran {
    place_area(app, args, BoardPlaceTool::Fill)
}

/// `place_board_region document=<board> layer=<copper> corners=.. [net=..]`.
pub(super) fn place_region(app: &mut Signex, args: &CommandArgs) -> Ran {
    place_area(app, args, BoardPlaceTool::SolidRegion)
}

/// `place_board_keepout document=<board> layer=<copper or keep-out>
/// corners=.. [forbids=<kinds>]` (#4355).
pub(super) fn place_keepout(app: &mut Signex, args: &CommandArgs) -> Ran {
    place_area(app, args, BoardPlaceTool::Keepout)
}

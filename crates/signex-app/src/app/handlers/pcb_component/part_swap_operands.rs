//! `swap_pins` and `swap_gates` from their operands (#2410): an agent or the
//! CLI names the board (`document`), the component (`ids`, its uuid, or
//! `designator`) and the two pins (`pins=a,b`, pad numbers) or gates
//! (`units=a,b`), and gets what the swap did as JSON. The same
//! `Signex::swap_part` as the board menu, which names the component by uuid.

use iced::Task;
use serde_json::json;
use signex_engine::pcb::placement;

use super::part_swap::SwapRequest;
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue, component_by_uuid};
use crate::app::state::commands::part_members::{pair, unit_pair};
use crate::app::{Message, Signex};

type Ran = (CommandOutcome, Task<Message>);

fn refused(reason: impl Into<String>) -> Ran {
    let reason = reason.into();
    (CommandOutcome::disabled(reason), Task::none())
}

/// Run `request` built from the operands on the component they name.
fn swap(app: &mut Signex, args: &CommandArgs, request: Result<SwapRequest, String>) -> Ran {
    let board = match app.named_output_board(args) {
        Ok(board) => board,
        Err(reason) => return refused(reason),
    };
    let request = match request {
        Ok(request) => request,
        Err(reason) => return refused(reason),
    };
    let Some(pcb) = app.document_state.pcb_board(&board) else {
        return refused("the board is not open");
    };
    let footprint = match component_by_uuid(pcb, args) {
        Ok(Some(footprint)) => footprint,
        Ok(None) => {
            let designator = match args.operand("designator") {
                Some(OperandValue::Text(text)) => text.as_str(),
                _ => "",
            };
            let stored = app.document_state.stored_reference_for(&board, designator);
            match placement::by_designator(pcb, stored) {
                Ok(footprint) => footprint,
                Err(reason) => return refused(reason),
            }
        }
        Err(reason) => return (CommandOutcome::Disabled { reason }, Task::none()),
    };
    match app.swap_part(&board, footprint, &request, args.context.from_view) {
        Ok(report) => {
            let mut answer = serde_json::to_value(&report).unwrap_or_else(|_| json!({}));
            answer["document"] = json!(board.display().to_string());
            (CommandOutcome::Answered(answer), Task::none())
        }
        Err(reason) => refused(reason),
    }
}

/// `swap_pins document=<board> (ids=<uuid> | designator=<ref>) pins=<a>,<b>`.
pub(crate) fn swap_pins(app: &mut Signex, args: &CommandArgs) -> Ran {
    // The board menu sends the pad numbers as they are, spaces included.
    let request = pair(args.operand("pins"), "pins", args.context.from_view)
        .map(|(a, b)| SwapRequest::Pins(a, b));
    swap(app, args, request)
}

/// `swap_gates document=<board> (ids=<uuid> | designator=<ref>) units=<a>,<b>`.
pub(crate) fn swap_gates(app: &mut Signex, args: &CommandArgs) -> Ran {
    let request = unit_pair(args.operand("units")).map(|(a, b)| SwapRequest::Gates(a, b));
    swap(app, args, request)
}

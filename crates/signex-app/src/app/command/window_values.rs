//! What the window adds to a command's operands before the core plans it:
//! values only a window holds, for an operand the caller left out. The core
//! refuses a missing one and never picks it (ADR-0006, driving ports).

use std::borrow::Cow;

use signex_i18n::{ids, t};
use signex_types::format::pcb_layer_token;
use signex_types::pcb_graphic::BoardGraphicKind;

use super::{CommandArgs, OperandValue};
use crate::app::handlers::pcb_tune::{selected_tracks, text_operand};
use crate::app::state::commands::wires::corner_token;
use crate::app::{Signex, TuneMsg};
use crate::keymap::AppCommandId;

/// `args` with the window's value for each operand `command` takes one for
/// and the caller left out.
pub(super) fn with_window_values<'a>(
    app: &Signex,
    command: &AppCommandId,
    args: &'a CommandArgs,
) -> Cow<'a, CommandArgs> {
    let values = match command.as_str() {
        "place_wire" | "draw_wire" | "place_bus" | "draw_bus" => vec![run_corner(app, args)],
        "add_board_graphic" => vec![drawing_layer(app, args), frame_text(app, args)],
        "tune_net_length" => vec![tuned_tracks(app, args, TuneMsg::NetLengthRequested)],
        "tune_diff_pair" => vec![tuned_tracks(app, args, TuneMsg::DiffPairRequested)],
        _ => return Cow::Borrowed(args),
    };
    let mut filled = Cow::Borrowed(args);
    for (name, value) in values.into_iter().flatten() {
        let operands = &mut filled.to_mut().operands.values;
        operands.insert(name.to_string(), value);
    }
    filled
}

/// An operand's name and the window's value for it.
type WindowValue = Option<(&'static str, OperandValue)>;

/// `corner` of a wire or bus run: as the window's draw mode bends one.
fn run_corner(app: &Signex, args: &CommandArgs) -> WindowValue {
    if args.operand("corner").is_some() {
        return None;
    }
    let corner = corner_token(app.interaction_state.corner_rule);
    Some(("corner", OperandValue::Text(corner.to_string())))
}

/// `ids` of a length tuning that names no net: the tracks selected on the
/// board named, when it is the one in view.
fn tuned_tracks(app: &Signex, args: &CommandArgs, tuning: TuneMsg) -> WindowValue {
    if args.operand("ids").is_some() || text_operand(args, "net").is_some() {
        return None;
    }
    // A board that is not found is refused by the core, before its tracks.
    let board = app.named_output_board(args).ok()?;
    let tracks = selected_tracks(app, &board, tuning);
    (!tracks.is_empty()).then_some(("ids", OperandValue::Targets(tracks)))
}

/// `layer` of a drawing: the active layer of the board named.
fn drawing_layer(app: &Signex, args: &CommandArgs) -> WindowValue {
    if args.operand("layer").is_some() {
        return None;
    }
    // A board that is not found is refused by the core, before its layer.
    let board = app.named_output_board(args).ok()?;
    let active = app.pcb_layer_view(&board).active();
    Some(("layer", OperandValue::Text(pcb_layer_token(active))))
}

/// `text` of a text frame: the word its tool starts with, in the language of
/// the window.
fn frame_text(app: &Signex, args: &CommandArgs) -> WindowValue {
    let kind = match args.operand("kind") {
        Some(OperandValue::Text(kind)) => BoardGraphicKind::from_id(kind),
        _ => None,
    };
    if kind != Some(BoardGraphicKind::TextFrame) || args.operand("text").is_some() {
        return None;
    }
    let word = t!(app.ui_state.i18n, ids::PCB_TOOL_TEXT_FRAME_TEXT).into_string();
    Some(("text", OperandValue::Text(word)))
}

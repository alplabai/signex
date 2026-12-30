//! What the window adds to a wire or bus run from operands before the core
//! plans it (`state/commands/wires.rs`): the corner of its draw mode.

use std::borrow::Cow;

use super::{CommandArgs, OperandValue};
use crate::app::Signex;
use crate::app::state::commands::wires::corner_token;
use crate::keymap::AppCommandId;

/// `args` with `corner` as the window's draw mode bends a run, when `command`
/// is a wire's or a bus's and the caller left it out.
pub(super) fn with_corner<'a>(
    app: &Signex,
    command: &AppCommandId,
    args: &'a CommandArgs,
) -> Cow<'a, CommandArgs> {
    let bends = matches!(
        command.as_str(),
        "place_wire" | "draw_wire" | "place_bus" | "draw_bus" | "add_harness_wire"
    );
    if !bends || args.operand("corner").is_some() {
        return Cow::Borrowed(args);
    }
    let corner = corner_token(app.interaction_state.corner_rule);
    let mut filled = args.clone();
    (filled.operands.values).insert("corner".to_string(), OperandValue::Text(corner.to_string()));
    Cow::Owned(filled)
}

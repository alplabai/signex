//! What the router adds to an `ids` list of board items before the core reads
//! it (`state/queries/board_measure.rs`): the list as it was typed.

use std::borrow::Cow;

use super::{CommandArgs, OperandValue};
use crate::command::catalog::ids_take_item_refs;
use crate::keymap::AppCommandId;

/// `args` with `ids` as its typed text, when `command` takes item references.
/// A parsed uuid list holds each uuid once, so it does not say that one was
/// named twice.
pub(super) fn with_typed_ids<'a>(
    command: &AppCommandId,
    args: &'a CommandArgs,
) -> Cow<'a, CommandArgs> {
    let Some(typed) = args.operand_texts().get("ids") else {
        return Cow::Borrowed(args);
    };
    if !ids_take_item_refs(command.as_str()) {
        return Cow::Borrowed(args);
    }
    let mut filled = args.clone();
    (filled.operands.values).insert("ids".to_string(), OperandValue::Text(typed.clone()));
    Cow::Owned(filled)
}

#[cfg(test)]
#[path = "footprint_ids_tests.rs"]
mod tests;

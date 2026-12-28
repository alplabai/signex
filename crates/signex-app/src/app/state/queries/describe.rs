//! `describe` (#2326): how a command is called and what it answers with, as
//! JSON schemas. It reads the catalog only, so every surface answers alike.

use signex_commands::catalog::metadata_for_str;
use signex_commands::reply::{self, reply_data};

use super::{CallContext, DocumentState, OperandValues, QueryAnswer, text};
use crate::command::catalog::did_you_mean;

pub(super) fn describe(
    _docs: &DocumentState,
    _call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    let id = text(operands, "command").unwrap_or_default();
    let command = metadata_for_str(id)
        .ok_or_else(|| format!("unknown command `{id}`{}", did_you_mean(id)))?;
    reply_data(&reply::describe(command))
}

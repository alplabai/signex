//! `describe` (#2326): how a command is called and what it answers with, as
//! JSON schemas. It reads the installed catalog only, so every surface answers
//! alike.

use signex_commands::reply::{self, reply_data};

use super::{CallContext, DocumentState, OperandValues, QueryAnswer, text};

pub(super) fn describe(
    _docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    let id = text(operands, "command").unwrap_or_default();
    let command = (call.catalog.row(id))
        .ok_or_else(|| format!("unknown command `{id}`{}", call.catalog.did_you_mean(id)))?;
    Ok(reply_data(&reply::describe(command))?.into())
}

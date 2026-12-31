//! `describe` (#2326): how a command is called and what it answers with, as
//! JSON schemas. It reads the installed catalog only, so every surface answers
//! alike about a built-in command. A client of the agent socket is answered
//! about an extension's command as about an unknown one, installed or not
//! (`docs/DECISIONS.md`, 2026-12-31).

use signex_commands::is_extension_id;
use signex_commands::reply::{self, reply_data};

use super::{CallContext, DocumentState, OperandValues, QueryAnswer, text};

pub(super) fn describe(
    _docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    let id = text(operands, "command").unwrap_or_default();
    let to_a_client = call.is_from_a_client();
    let command = (call.catalog.row(id))
        .filter(|row| !(to_a_client && is_extension_id(row.id)))
        .ok_or_else(|| {
            let close = if to_a_client {
                call.catalog.did_you_mean_built_in(id)
            } else {
                call.catalog.did_you_mean(id)
            };
            format!("unknown command `{id}`{close}")
        })?;
    Ok(reply_data(&reply::describe(command))?.into())
}

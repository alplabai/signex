//! Catalog queries an extension adds: a read a headless caller asks, which
//! answers with data and changes nothing.
//!
//! As a command's, its row and its handler are read by the application core,
//! so this file names no iced type and no GUI state.

use std::fmt;
use std::sync::Arc;

use serde_json::Value;
use signex_commands::capability::{Capability, capability_of};
use signex_commands::catalog::{CommandMetadata, HeadlessUse, OperandKind};
use signex_i18n_ids::Translatable;

use super::RegisterError;
use crate::app::command::{CommandArgs, CommandOutcome};

/// What a query's handler returns: the answer, or the reason there is none.
type Handler = Arc<dyn Fn(&CommandArgs) -> Result<Value, Translatable> + Send + Sync>;

/// What a query says it takes. Every query says it, so "takes nothing" is
/// never read out of a row whose operands were forgotten. `describe` makes
/// the JSON Schema of the input from it; none is written by hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum QueryInput {
    /// The operands its catalog row lists, one at least.
    RowOperands,
    /// No operand at all; the row lists none.
    Empty,
}

/// One query an extension added: its catalog row and its handler.
#[derive(Clone)]
pub struct ExtensionQuery {
    metadata: &'static CommandMetadata,
    handler: Handler,
}

impl ExtensionQuery {
    pub(super) fn new<F>(metadata: &'static CommandMetadata, handler: F) -> Self
    where
        F: Fn(&CommandArgs) -> Result<Value, Translatable> + Send + Sync + 'static,
    {
        Self {
            metadata,
            handler: Arc::new(handler),
        }
    }

    /// The query's catalog row.
    pub fn row(&self) -> &'static CommandMetadata {
        self.metadata
    }

    /// Ask the handler with `args`, whose required operands are there.
    pub(crate) fn answer(&self, args: &CommandArgs) -> CommandOutcome {
        match (self.handler)(args) {
            Ok(answer) => CommandOutcome::Answered(answer),
            Err(reason) => CommandOutcome::Disabled { reason },
        }
    }
}

impl fmt::Debug for ExtensionQuery {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExtensionQuery")
            .field("id", &self.metadata.id)
            .finish_non_exhaustive()
    }
}

/// The checks of a query's row past its id, in the order their errors are
/// reported.
pub(super) fn check_query(
    metadata: &CommandMetadata,
    input: QueryInput,
) -> Result<(), RegisterError> {
    use RegisterError as Error;
    let id = || metadata.id.to_owned();
    match (input, metadata.operands.is_empty()) {
        (QueryInput::RowOperands, true) => return Err(Error::QueryInputUndeclared(id())),
        (QueryInput::Empty, false) => return Err(Error::QueryInputNotEmpty(id())),
        (QueryInput::RowOperands, false) | (QueryInput::Empty, true) => {}
    }
    // The handler gets no document state, so it could look neither up (#3867 E2).
    let takes = |kind| metadata.operands.iter().any(|operand| operand.kind == kind);
    if takes(OperandKind::Document) {
        return Err(Error::QueryTakesDocument(id()));
    }
    if takes(OperandKind::Targets) {
        return Err(Error::QueryTakesTargets(id()));
    }
    if metadata.headless_use() != Some(HeadlessUse::Runs) {
        return Err(Error::QueryNotHeadless(id()));
    }
    if metadata.needs_network {
        return Err(Error::QueryNeedsNetwork(id()));
    }
    let flags = metadata.flags;
    let writes = flags.mutates_doc || flags.undoable || flags.writes_user_config;
    if writes || capability_of(metadata) != Some(Capability::Read) {
        return Err(Error::QueryNotARead(id()));
    }
    Ok(())
}

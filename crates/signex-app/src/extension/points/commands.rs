//! Catalog commands an extension adds, and its queries (`queries`).
//!
//! The application core reads this table (ADR-0006), so this file names no
//! iced type and no GUI state. A command's id is `ext.<name>.<command>`
//! under its owner's prefix, never in `scripts/catalog-ids.txt`. Headless runs
//! follow the core's rules: the row's flags say whether the command runs
//! headless or only in a window, and its handler is UI-free either way.

use std::any::Any;
use std::fmt;
use std::sync::Arc;

use serde_json::Value;
use signex_commands::AppCommandId;
use signex_commands::catalog::{CommandMetadata, HeadlessUse};
use signex_i18n_ids::Translatable;

use super::queries::check_query;
use super::{ExtensionQuery, QueryInput, RegisterError};
use crate::app::command::{AppCommandsBuilder, CommandArgs};
use crate::extension::{ExtensionId, ExtensionMsg};

/// What a command's handler returns: the message for its owner's
/// [`Extension::update`](crate::extension::Extension::update), or the reason
/// it did nothing.
type Handler = Arc<dyn Fn(&CommandArgs) -> Result<ExtensionMsg, Translatable> + Send + Sync>;

/// One command an extension added: its catalog row and its handler. A clone
/// is the same command: the app's registry holds one of what the extension's
/// points list.
#[derive(Clone)]
pub struct ExtensionCommand {
    metadata: &'static CommandMetadata,
    handler: Handler,
}

impl ExtensionCommand {
    /// The command's catalog row.
    pub fn metadata(&self) -> &'static CommandMetadata {
        self.metadata
    }

    /// Run the handler on `args`.
    pub(crate) fn handle(&self, args: &CommandArgs) -> Result<ExtensionMsg, Translatable> {
        (self.handler)(args)
    }
}

impl fmt::Debug for ExtensionCommand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExtensionCommand")
            .field("id", &self.metadata.id)
            .finish_non_exhaustive()
    }
}

/// The catalog commands and queries one extension adds, each in the order it
/// added them.
pub struct CatalogCommands {
    owner: ExtensionId,
    commands: Vec<ExtensionCommand>,
    queries: Vec<ExtensionQuery>,
    pub(super) errors: Vec<RegisterError>,
}

impl CatalogCommands {
    pub(super) fn new(owner: ExtensionId) -> Self {
        Self {
            owner,
            commands: Vec::new(),
            queries: Vec::new(),
            errors: Vec::new(),
        }
    }

    /// Add the command `metadata` describes. `handler` runs each time the
    /// command is dispatched, from any surface: it returns the payload of the
    /// [`ExtensionMsg`] the owner's `update` then receives, or the reason the
    /// command did nothing. It reads only `args` and names no GUI state.
    ///
    /// A refused row is not added, and install refuses the whole set of
    /// extensions with the first refusal (`InstallError::Refused`).
    pub fn add<T, F>(
        &mut self,
        metadata: &'static CommandMetadata,
        handler: F,
    ) -> Result<(), RegisterError>
    where
        T: Any + fmt::Debug + Send + Sync,
        F: Fn(&CommandArgs) -> Result<T, Translatable> + Send + Sync + 'static,
    {
        self.check(metadata)
            .inspect_err(|error| self.errors.push(error.clone()))?;
        let owner = self.owner.clone();
        self.commands.push(ExtensionCommand {
            metadata,
            handler: Arc::new(move |args| {
                handler(args).map(|payload| ExtensionMsg::new(owner.clone(), payload))
            }),
        });
        Ok(())
    }

    /// Add the query `metadata` describes: a read a headless caller asks, with
    /// `input` saying what it takes. `handler` runs each time it is asked and
    /// returns the answer, or the reason there is none. It reads only `args`,
    /// which hold every required operand of the row, and what it captured; it
    /// changes nothing, names no GUI state and never blocks.
    ///
    /// Refused, as [`Self::add`] refuses, when `input` and the row do not
    /// agree, or when the row is not that of a headless read off the network.
    pub fn add_query<F>(
        &mut self,
        metadata: &'static CommandMetadata,
        input: QueryInput,
        handler: F,
    ) -> Result<(), RegisterError>
    where
        F: Fn(&CommandArgs) -> Result<Value, Translatable> + Send + Sync + 'static,
    {
        self.check_id(metadata.id)
            .and_then(|()| check_query(metadata, input))
            .inspect_err(|error| self.errors.push(error.clone()))?;
        self.queries.push(ExtensionQuery::new(metadata, handler));
        Ok(())
    }

    /// The checks of an id, a command's or a query's: the two share one set.
    fn check_id(&self, id: &str) -> Result<(), RegisterError> {
        use RegisterError as Error;
        let raw = id.to_owned();
        if crate::command::catalog::metadata_for_str(id).is_some() {
            return Err(Error::ShadowsBuiltIn(raw));
        }
        if !self.owner.owns(id) {
            return Err(Error::NotOwned(raw));
        }
        AppCommandId::new(id).map_err(|_| Error::InvalidId(raw.clone()))?;
        if self.get(id).is_some() || self.query(id).is_some() {
            return Err(Error::Duplicate(raw));
        }
        Ok(())
    }

    /// The checks of [`Self::add`], in the order their errors are reported.
    fn check(&self, metadata: &CommandMetadata) -> Result<(), RegisterError> {
        use RegisterError as Error;
        self.check_id(metadata.id)?;
        let raw = metadata.id.to_owned();
        if !metadata.operands.is_empty() {
            return Err(Error::TakesOperands(raw));
        }
        if metadata.flags.mutates_doc || metadata.flags.undoable {
            return Err(Error::MutatesDocument(raw));
        }
        match metadata.headless_use() {
            Some(HeadlessUse::WindowOnly | HeadlessUse::Runs) => Ok(()),
            None => Err(Error::HeadlessUndecided(raw)),
        }
    }

    /// The command added under `id`.
    pub fn get(&self, id: &str) -> Option<&ExtensionCommand> {
        self.commands
            .iter()
            .find(|command| command.metadata.id == id)
    }

    /// The commands added, in the order they were added.
    pub fn iter(&self) -> impl Iterator<Item = &ExtensionCommand> {
        self.commands.iter()
    }

    /// The query added under `id`.
    pub fn query(&self, id: &str) -> Option<&ExtensionQuery> {
        self.queries.iter().find(|query| query.row().id == id)
    }

    /// The queries added, in the order they were added.
    pub fn queries(&self) -> impl Iterator<Item = &ExtensionQuery> {
        self.queries.iter()
    }

    /// Were no commands and no queries added?
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty() && self.queries.is_empty()
    }

    /// `registry` with these commands and queries, each under its own row.
    pub(crate) fn registered_in(&self, registry: AppCommandsBuilder) -> AppCommandsBuilder {
        let registry = (self.commands.iter()).fold(registry, |registry, command| {
            registry.outside_command(command.metadata, command.clone())
        });
        (self.queries.iter()).fold(registry, |registry, query| {
            registry.outside_query(query.row(), query.clone())
        })
    }
}

impl fmt::Debug for CatalogCommands {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CatalogCommands")
            .field("owner", &self.owner)
            .field("commands", &self.commands)
            .field("queries", &self.queries)
            .field("errors", &self.errors)
            .finish()
    }
}

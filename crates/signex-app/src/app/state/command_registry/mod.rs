//! Which catalog commands are registered, and how each runs from its
//! operands (ADR-0006, "Contexts register; boundaries iterate a contract").
//! It is filled once, while the app is made, and an id registered twice
//! fails that. `H` is what the shell runs a command by, so nothing here
//! names iced.
//!
//! An id is GUI-only, is the shell's own (`command/shell_commands.rs`), runs
//! a handler of the core (`state/commands/`) or one of the old table
//! (`command/operand_handlers.rs`), is answered by a query of the core
//! (`state/queries/`), or is not registered (a query that has not moved, or a
//! command the bridge alone runs). That the shell runs a command does not say
//! it needs a window: the catalog's `window_only` lists say that.

use std::collections::BTreeMap;
use std::fmt;

use super::commands::CoreHandler;
use super::queries::CoreQuery;

/// The commands of the window alone, one list per area. The table sits with
/// the catalog, whose headless refusal the command line reads without the app.
pub(crate) use signex_commands::catalog::window_only::GUI_ONLY;

#[cfg(test)]
mod tests;

/// How a registered command runs from its operands.
#[derive(Debug, Clone, Copy)]
pub(crate) enum CommandRoute<H> {
    /// It does not: it belongs to the window alone.
    GuiOnly,
    /// This handler of the core plans it, and the router runs the plan.
    Core(CoreHandler),
    /// This query of the core answers it. An id of the query commands
    /// (`command/queries`) is asked there, never as a command.
    Query(CoreQuery),
    /// The shell runs it: it changes only what the shell holds. `None`: it
    /// takes no operands, and the window's own message runs it.
    Shell(Option<H>),
    /// This handler runs it, and it has not moved yet.
    Handler(H),
}

/// An id registered a second time.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct DuplicateCommand(pub(crate) &'static str);

impl fmt::Display for DuplicateCommand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the command `{}` is registered twice", self.0)
    }
}

impl std::error::Error for DuplicateCommand {}

/// The registered commands, by id.
#[derive(Debug)]
pub(crate) struct CommandRegistry<H> {
    routes: BTreeMap<&'static str, CommandRoute<H>>,
}

impl<H> CommandRegistry<H> {
    /// How `id` runs from its operands; `None` when it is not registered.
    pub(crate) fn route(&self, id: &str) -> Option<&CommandRoute<H>> {
        self.routes.get(id)
    }

    /// The query registered as `id`, to hand to the router
    /// (`run_core_query`); `None` when `id` is not registered as one.
    pub(crate) fn query(&self, id: &str) -> Option<CoreQuery> {
        let Some(CommandRoute::Query(query)) = self.route(id) else {
            return None;
        };
        Some(*query)
    }
}

/// A registry being filled.
#[derive(Debug)]
pub(crate) struct CommandRegistryBuilder<H> {
    entries: Vec<(&'static str, CommandRoute<H>)>,
}

impl<H> CommandRegistryBuilder<H> {
    pub(crate) fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Register `ids` as commands of the window alone.
    pub(crate) fn gui_only(self, ids: impl IntoIterator<Item = &'static str>) -> Self {
        self.with(ids.into_iter().map(|id| (id, CommandRoute::GuiOnly)))
    }

    /// Register each id with the handler of the core that plans it.
    pub(crate) fn core(self, table: impl IntoIterator<Item = (&'static str, CoreHandler)>) -> Self {
        let routes = table.into_iter();
        self.with(routes.map(|(id, handler)| (id, CommandRoute::Core(handler))))
    }

    /// Register each id with the query of the core that answers it.
    pub(crate) fn queries(
        self,
        table: impl IntoIterator<Item = (&'static str, CoreQuery)>,
    ) -> Self {
        let routes = table.into_iter();
        self.with(routes.map(|(id, query)| (id, CommandRoute::Query(query))))
    }

    /// Register each id as the shell's own, with the handler that runs its
    /// operands if it takes any.
    pub(crate) fn shell(self, table: impl IntoIterator<Item = (&'static str, Option<H>)>) -> Self {
        let routes = table.into_iter();
        self.with(routes.map(|(id, handler)| (id, CommandRoute::Shell(handler))))
    }

    /// Register each id with the handler that runs it.
    pub(crate) fn handlers(self, table: impl IntoIterator<Item = (&'static str, H)>) -> Self {
        let routes = table.into_iter();
        self.with(routes.map(|(id, handler)| (id, CommandRoute::Handler(handler))))
    }

    fn with(self, more: impl Iterator<Item = (&'static str, CommandRoute<H>)>) -> Self {
        Self {
            entries: self.entries.into_iter().chain(more).collect(),
        }
    }

    /// The registry, or the first id registered twice.
    pub(crate) fn build(self) -> Result<CommandRegistry<H>, DuplicateCommand> {
        let mut routes = BTreeMap::new();
        for (id, route) in self.entries {
            if routes.insert(id, route).is_some() {
                return Err(DuplicateCommand(id));
            }
        }
        Ok(CommandRegistry { routes })
    }
}

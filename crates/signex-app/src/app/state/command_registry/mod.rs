//! Which catalog commands are registered, and how each runs from its
//! operands (ADR-0006, "Contexts register; boundaries iterate a contract").
//! It is filled once, while the app is made, with the catalog rows it is made
//! for, and an id registered twice fails that. Dispatch and its gate, operand
//! parsing, edit lists, the agent channel, admission, the journal, the Command
//! Log, `describe` and "did you mean" look a row up here, never in the
//! built-in table; what greys a menu, button or palette row
//! (`enablement::is_enabled`) still reads that table. `H` is what the shell
//! runs a command by and `Q` what it answers a query by, so nothing here names
//! iced.
//!
//! An id is GUI-only, is the shell's own (`command/shell_commands.rs`), runs
//! a handler of the core (`state/commands/`) or one of the old table
//! (`command/operand_handlers.rs`), is a query, answered by the core
//! (`state/queries/`, or `state/reads/` when it may need files) or still by
//! the shell (`command/queries/`), is a report
//! of the core, or is not registered (a command the bridge alone runs). That
//! the shell runs a command does not say it needs a window: the catalog's
//! `window_only` lists say that.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use signex_commands::catalog::{CommandMetadata, DuplicateRow, InstalledCatalog};

use super::commands::CoreHandler;
use super::queries::CoreQuery;
use super::reads::{ProjectReads, ReadingQuery};

/// The commands of the window alone, one list per area. The table sits with
/// the catalog, whose headless refusal the command line reads without the app.
pub(crate) use signex_commands::catalog::window_only::GUI_ONLY;

#[cfg(test)]
mod tests;

/// How a registered command runs from its operands.
#[derive(Debug, Clone, Copy)]
pub(crate) enum CommandRoute<H, Q> {
    /// It does not: it belongs to the window alone.
    GuiOnly,
    /// This handler of the core plans it, and the router runs the plan.
    Core(CoreHandler),
    /// It is a query: asked through `run_query`, never as a command. An id is
    /// a query exactly when this is its route.
    Query(QueryRoute<Q>),
    /// A read of the core that answers as a command, not as a query.
    Report(CoreQuery),
    /// The shell runs it: it changes only what the shell holds. `None`: it
    /// takes no operands, and the window's own message runs it.
    Shell(Option<H>),
    /// This handler runs it, and it has not moved yet.
    Handler(H),
}

/// Who answers a query. Outside this module only `run_query` tells the
/// variants apart, so another way to answer is added here and there.
#[derive(Debug, Clone, Copy)]
pub(crate) enum QueryRoute<Q> {
    /// This query of the core.
    Core(CoreQuery),
    /// This query of the core, which may need files that are not open.
    Reads(ReadingQuery),
    /// The shell: the query has not moved yet.
    Shell(ShellQuery<Q>),
}

impl<Q> QueryRoute<Q> {
    /// Does the query run a check?
    pub(crate) fn is_check(&self) -> bool {
        matches!(self, Self::Shell(query) if query.is_check)
    }
}

/// One query the shell answers.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ShellQuery<Q> {
    pub(crate) answer: Q,
    /// Whether it runs a check, which says nothing in Messages: its report
    /// names what it did not read.
    pub(crate) is_check: bool,
    /// What it reads of its project in one go, open documents and files
    /// together: `run_query` then lets it answer from one state of the
    /// project only. `None`: it does not join the two.
    pub(crate) reads: Option<ProjectReads>,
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

impl From<DuplicateRow> for DuplicateCommand {
    fn from(twice: DuplicateRow) -> Self {
        Self(twice.0)
    }
}

/// The registered commands, by id, and the catalog rows they were built with.
#[derive(Debug)]
pub(crate) struct CommandRegistry<H, Q> {
    /// Shared with the call context of a query (`describe`).
    catalog: Arc<InstalledCatalog>,
    routes: BTreeMap<&'static str, CommandRoute<H, Q>>,
}

impl<H, Q> CommandRegistry<H, Q> {
    /// The catalog rows the registry was built with, those of the commands
    /// the bridge alone runs too.
    pub(crate) fn catalog(&self) -> &Arc<InstalledCatalog> {
        &self.catalog
    }

    /// The catalog row of `id`; `None` when the app was built without one.
    pub(crate) fn row(&self, id: &str) -> Option<&'static CommandMetadata> {
        self.catalog.row(id)
    }

    /// How `id` runs from its operands; `None` when it is not registered.
    pub(crate) fn route(&self, id: &str) -> Option<&CommandRoute<H, Q>> {
        self.routes.get(id)
    }

    /// Who answers the query `id`; `None` when `id` is not a query.
    pub(crate) fn query(&self, id: &str) -> Option<&QueryRoute<Q>> {
        match self.route(id) {
            Some(CommandRoute::Query(query)) => Some(query),
            _ => None,
        }
    }

    /// Is `id` a query?
    pub(crate) fn is_query(&self, id: &str) -> bool {
        self.query(id).is_some()
    }

    /// Is `id` a query that runs a check?
    pub(crate) fn is_check(&self, id: &str) -> bool {
        self.query(id).is_some_and(QueryRoute::is_check)
    }

    /// The read of the core behind `id`, a query or a report, to hand to
    /// `run_core_query`; `None` when the core does not answer `id`.
    pub(crate) fn core_read(&self, id: &str) -> Option<CoreQuery> {
        match self.route(id) {
            Some(CommandRoute::Query(QueryRoute::Core(read)) | CommandRoute::Report(read)) => {
                Some(*read)
            }
            _ => None,
        }
    }

    /// Every id registered as a query, sorted.
    #[cfg(test)]
    pub(crate) fn query_ids(&self) -> impl Iterator<Item = &'static str> {
        (self.routes.iter())
            .filter(|(_, route)| matches!(route, CommandRoute::Query(_)))
            .map(|(id, _)| *id)
    }
}

/// A registry being filled.
#[derive(Debug)]
pub(crate) struct CommandRegistryBuilder<H, Q> {
    catalog: InstalledCatalog,
    entries: Vec<(&'static str, CommandRoute<H, Q>)>,
}

impl<H, Q> CommandRegistryBuilder<H, Q> {
    /// An empty registry over the rows of `catalog`.
    pub(crate) fn new(catalog: InstalledCatalog) -> Self {
        Self {
            catalog,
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
        self.with(routes.map(|(id, query)| (id, CommandRoute::Query(QueryRoute::Core(query)))))
    }

    /// Register each id with the query of the core that may read files.
    pub(crate) fn reading_queries(
        self,
        table: impl IntoIterator<Item = (&'static str, ReadingQuery)>,
    ) -> Self {
        let routes = table.into_iter();
        self.with(routes.map(|(id, query)| (id, CommandRoute::Query(QueryRoute::Reads(query)))))
    }

    /// Register each id with the query the shell still answers.
    pub(crate) fn shell_queries(
        self,
        table: impl IntoIterator<Item = (&'static str, ShellQuery<Q>)>,
    ) -> Self {
        let routes = table.into_iter();
        self.with(routes.map(|(id, query)| (id, CommandRoute::Query(QueryRoute::Shell(query)))))
    }

    /// Register each id with the read of the core that answers it as a
    /// command.
    pub(crate) fn reports(
        self,
        table: impl IntoIterator<Item = (&'static str, CoreQuery)>,
    ) -> Self {
        let routes = table.into_iter();
        self.with(routes.map(|(id, report)| (id, CommandRoute::Report(report))))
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

    fn with(self, more: impl Iterator<Item = (&'static str, CommandRoute<H, Q>)>) -> Self {
        Self {
            catalog: self.catalog,
            entries: self.entries.into_iter().chain(more).collect(),
        }
    }

    /// The registry, or the first id registered twice.
    pub(crate) fn build(self) -> Result<CommandRegistry<H, Q>, DuplicateCommand> {
        let mut routes = BTreeMap::new();
        for (id, route) in self.entries {
            if routes.insert(id, route).is_some() {
                return Err(DuplicateCommand(id));
            }
        }
        Ok(CommandRegistry {
            catalog: Arc::new(self.catalog),
            routes,
        })
    }
}

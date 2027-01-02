//! Which catalog commands are registered, and how each runs from its
//! operands (ADR-0006, "Contexts register; boundaries iterate a contract").
//! It is filled once, while the app is made, with the catalog rows it is made
//! for, and an id registered twice fails that. Dispatch and its gate, operand
//! parsing, edit lists, the agent channel, admission, the journal, the Command
//! Log, `describe`, "did you mean", the palette's list, the keyboard shortcuts
//! page and what greys a menu, button or palette row look a row up here, never
//! in the built-in table. `H` is what the shell runs a command by and `Q` what
//! it answers a query by, so nothing here names iced; `X` and `Y` are the
//! same for what an extension adds, so nothing here names the extension API.
//!
//! An id is GUI-only, is the shell's own (`command/shell_commands.rs`), runs
//! a handler of the core (`state/commands/`) or one of the old table
//! (`command/operand_handlers.rs`), is a query, answered by the core
//! (`state/queries/`, or `state/reads/` when it may need files) or still by
//! the shell (`command/queries/`), is a report
//! of the core, comes from outside the app (an extension's command or query,
//! always with its catalog row), or is not registered (a command the bridge
//! alone runs). That
//! the shell runs a command does not say it needs a window: the catalog's
//! `window_only` lists say that.

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::fmt;
use std::sync::Arc;

use signex_commands::catalog::{CommandMetadata, DuplicateRow, InstalledCatalog};

use super::commands::CoreHandler;
use super::queries::{CoreQuery, CountingQuery};
use super::reads::{ProjectReads, ReadingQuery};

/// The commands of the window alone, one list per area. The table sits with
/// the catalog, whose headless refusal the command line reads without the app.
pub(crate) use signex_commands::catalog::window_only::GUI_ONLY;

#[cfg(test)]
mod tests;

/// How a registered command runs from its operands.
#[derive(Debug, Clone)]
pub(crate) enum CommandRoute<H, Q, X = Infallible, Y = Infallible> {
    /// It does not: it belongs to the window alone.
    GuiOnly,
    /// This handler of the core plans it, and the router runs the plan.
    Core(CoreHandler),
    /// It is a query: asked through `run_query`, never as a command. An id is
    /// a query exactly when this is its route.
    Query(QueryRoute<Q, Y>),
    /// A read of the core that answers as a command, not as a query.
    Report(CoreQuery),
    /// The shell runs it: it changes only what the shell holds. `None`: it
    /// takes no operands, and the window's own message runs it.
    Shell(Option<H>),
    /// This handler runs it, and it has not moved yet.
    Handler(H),
    /// This command an extension added runs it.
    Outside(X),
}

/// Who answers a query. Outside this module only `run_query` tells the
/// variants apart, so another way to answer is added here and there.
#[derive(Debug, Clone)]
pub(crate) enum QueryRoute<Q, Y = Infallible> {
    /// This query of the core.
    Core(CoreQuery),
    /// This query of the core, which may need files that are not open.
    Reads(ReadingQuery),
    /// This query of the core, over the connection counts of a board.
    Counts(CountingQuery),
    /// The shell: the query has not moved yet.
    Shell(ShellQuery<Q>),
    /// This query an extension added.
    Outside(Y),
}

impl<Q, Y> QueryRoute<Q, Y> {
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
pub(crate) struct CommandRegistry<H, Q, X = Infallible, Y = Infallible> {
    /// Shared with the call context of a query (`describe`).
    catalog: Arc<InstalledCatalog>,
    routes: BTreeMap<&'static str, CommandRoute<H, Q, X, Y>>,
}

impl<H, Q, X, Y> CommandRegistry<H, Q, X, Y> {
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
    pub(crate) fn route(&self, id: &str) -> Option<&CommandRoute<H, Q, X, Y>> {
        self.routes.get(id)
    }

    /// Who answers the query `id`; `None` when `id` is not a query.
    pub(crate) fn query(&self, id: &str) -> Option<&QueryRoute<Q, Y>> {
        match self.route(id) {
            Some(CommandRoute::Query(query)) => Some(query),
            _ => None,
        }
    }

    /// The command an extension added as `id`; `None` for any other id, a
    /// query of an extension too.
    pub(crate) fn outside_command(&self, id: &str) -> Option<&X> {
        match self.route(id) {
            Some(CommandRoute::Outside(command)) => Some(command),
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

/// An id with the way it runs.
type Entry<H, Q, X, Y> = (&'static str, CommandRoute<H, Q, X, Y>);

/// A registry being filled.
#[derive(Debug)]
pub(crate) struct CommandRegistryBuilder<H, Q, X = Infallible, Y = Infallible> {
    catalog: InstalledCatalog,
    /// The rows from outside the app, which follow those of `catalog`.
    outside: Vec<&'static CommandMetadata>,
    entries: Vec<Entry<H, Q, X, Y>>,
}

impl<H, Q, X, Y> CommandRegistryBuilder<H, Q, X, Y> {
    /// An empty registry over the rows of `catalog`.
    pub(crate) fn new(catalog: InstalledCatalog) -> Self {
        Self {
            catalog,
            outside: Vec::new(),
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

    /// Register each id with the query of the core over connection counts.
    pub(crate) fn counting_queries(
        self,
        table: impl IntoIterator<Item = (&'static str, CountingQuery)>,
    ) -> Self {
        let routes = table.into_iter();
        self.with(routes.map(|(id, query)| (id, CommandRoute::Query(QueryRoute::Counts(query)))))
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

    /// Register a command an extension adds, with its catalog row: the two
    /// come together, so none is installed without the row that names it and
    /// that admission decides by.
    pub(crate) fn outside_command(self, row: &'static CommandMetadata, command: X) -> Self {
        self.with_row(row, CommandRoute::Outside(command))
    }

    /// Register a query an extension adds, with its catalog row, as
    /// [`Self::outside_command`] does.
    pub(crate) fn outside_query(self, row: &'static CommandMetadata, query: Y) -> Self {
        self.with_row(row, CommandRoute::Query(QueryRoute::Outside(query)))
    }

    fn with_row(mut self, row: &'static CommandMetadata, route: CommandRoute<H, Q, X, Y>) -> Self {
        self.outside.push(row);
        self.with(std::iter::once((row.id, route)))
    }

    fn with(self, more: impl Iterator<Item = Entry<H, Q, X, Y>>) -> Self {
        Self {
            entries: self.entries.into_iter().chain(more).collect(),
            ..self
        }
    }

    /// The registry, or the first id registered twice.
    pub(crate) fn build(self) -> Result<CommandRegistry<H, Q, X, Y>, DuplicateCommand> {
        let catalog = InstalledCatalog::new(self.catalog.rows().chain(self.outside))?;
        let mut routes = BTreeMap::new();
        for (id, route) in self.entries {
            if routes.insert(id, route).is_some() {
                return Err(DuplicateCommand(id));
            }
        }
        Ok(CommandRegistry {
            catalog: Arc::new(catalog),
            routes,
        })
    }
}

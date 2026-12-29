//! Which catalog commands are registered, and how each runs from its
//! operands (ADR-0006, "Contexts register; boundaries iterate a contract").
//! It is filled once, while the app is made, and an id registered twice
//! fails that. `H` is what the shell runs a command by, so nothing here
//! names iced.
//!
//! An id is GUI-only, runs a handler of the core (`state/commands/`) or one
//! of the old table (`command/operand_handlers.rs`), or is not registered (a
//! query, or a command the bridge alone runs).

use std::collections::BTreeMap;
use std::fmt;

use super::commands::CoreHandler;

#[cfg(test)]
mod tests;

/// The commands of the window alone, one list per area: they only open a
/// panel or dialog or move a highlight, and change no document
/// (docs/architecture/adr-0006-command-inventory.md, question 2).
pub(crate) const GUI_ONLY: &[&[&str]] = &[NETS];

const NETS: &[&str] = &[
    "clear_net_highlighting",
    "go_to_net_partner",
    "highlight_net_under_cursor",
    "highlight_related_net_objects",
    "next_highlighted_net_item",
    "open_compiled_design",
    "open_diff_pair_classes",
    "open_harness_definitions",
    "open_net_classes",
    "open_net_classes_panel",
    "open_net_color_palette",
    "open_net_inspector",
    "previous_highlighted_net_item",
];

/// How a registered command runs from its operands.
#[derive(Debug, Clone, Copy)]
pub(crate) enum CommandRoute<H> {
    /// It does not: it belongs to the window alone.
    GuiOnly,
    /// This handler of the core plans it, and the router runs the plan.
    Core(CoreHandler),
    /// This handler runs it.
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

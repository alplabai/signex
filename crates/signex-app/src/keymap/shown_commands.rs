//! The commands a keymap surface shows, by the rows the app installed
//! (ADR-0006, "The registry is open at construction").

use signex_commands::is_extension_id;

use super::{AppCommandId, ExtensionCommandNames};
use crate::command::catalog::{CatalogTextExt, CommandMetadata, InstalledCatalog, fallback_label};

/// The installed catalog and the names of the installed extensions' commands.
///
/// An extension's command is described by `extensions` alone, because a
/// surface shows it with its extension's name (`docs/DECISIONS.md`,
/// 2026-11-25). So [`Self::row`] and [`Self::rows`] leave it out.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ShownCommands<'a> {
    pub(crate) installed: &'a InstalledCatalog,
    pub(crate) extensions: &'a ExtensionCommandNames,
}

impl<'a> ShownCommands<'a> {
    /// The installed row of `command`.
    pub(crate) fn row(self, command: &AppCommandId) -> Option<&'static CommandMetadata> {
        self.installed
            .row(command.as_str())
            .filter(|row| !is_extension_id(row.id))
    }

    /// The installed rows, in catalog order.
    pub(crate) fn rows(self) -> impl Iterator<Item = &'static CommandMetadata> + 'a {
        self.installed.rows().filter(|row| !is_extension_id(row.id))
    }

    /// The name of `command` in a sentence: its row's label, else its id
    /// spelled out.
    pub(crate) fn label_in(self, i18n: &signex_i18n::I18n, command: &AppCommandId) -> String {
        self.row(command)
            .map_or_else(|| fallback_label(command), |row| row.label_in(i18n))
    }
}

//! The palette lists the rows of the app's own registry (ADR-0006, "The
//! registry is open at construction"). The Preferences page checks the same
//! beside its own tests.

use signex_i18n_ids::command_ids;

use super::queries::tests::{SHEET, app_with};
use crate::app::command_palette::{CommandAction, build_catalog};
use crate::app::state::command_registry::CommandRegistryBuilder;
use crate::command::catalog::{CommandGroup, CommandMetadata, InstalledCatalog};

/// Ids the bridge runs, with words of their own. The second acts on a board.
static PREFERENCES: CommandMetadata = CommandMetadata {
    id: "open_preferences",
    category: "outside",
    label: command_ids::CMD_DUPLICATE,
    ..CommandMetadata::DEFAULT
};
static SELECT_ALL: CommandMetadata = CommandMetadata {
    id: "select_all",
    category: "outside",
    label: command_ids::CMD_UNDO,
    group: CommandGroup::Pcb,
    ..CommandMetadata::DEFAULT
};

/// With a sheet in front, the board's command is left out by its row.
#[test]
fn the_palette_lists_the_installed_rows() {
    let mut app = app_with(&[("a.snxsch", SHEET)]);
    let catalog = InstalledCatalog::new([&PREFERENCES, &SELECT_ALL]).expect("each id once");
    app.commands = CommandRegistryBuilder::new(catalog)
        .build()
        .expect("no route");
    let listed: Vec<_> = build_catalog(&app)
        .into_iter()
        .filter_map(|entry| match entry.action {
            CommandAction::Command(id) => Some((id.as_str().to_string(), entry.label)),
            _ => None,
        })
        .collect();
    assert_eq!(
        listed,
        [("open_preferences".to_string(), "Duplicate".to_string())]
    );
}

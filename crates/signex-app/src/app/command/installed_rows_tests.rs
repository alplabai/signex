//! A command row only the app's own registry holds is known to dispatch, the
//! edit lists and the Command Log (ADR-0006, "The registry is open at
//! construction"). The agent channel, the journal and the full-window gate
//! check the same beside their own tests.

use std::time::Duration;

use serde_json::Map;
use signex_i18n_ids::command_ids;

use super::agent_edits::list_refusal;
use super::queries::tests::{SHEET, app_with};
use super::{CommandArgs, CommandOutcome, built_in_commands};
use crate::app::Signex;
use crate::app::command::AppCommands;
use crate::app::state::command_registry::CommandRegistryBuilder;
use crate::command::catalog::{
    CatalogTextExt, CommandFlags, CommandMetadata, InstalledCatalog, all_metadata,
};
use crate::keymap::AppCommandId;
use crate::panels::command_log::{LogOutcome, LogRow, LogSource};

static ROW: CommandMetadata = CommandMetadata {
    id: "edit_from_outside",
    category: "edit",
    label: command_ids::CMD_DUPLICATE,
    flags: CommandFlags::MUTATES,
    ..CommandMetadata::DEFAULT
};

fn outside() -> AppCommandId {
    AppCommandId::new(ROW.id).expect("a valid id")
}

/// A registry with the built-in rows and [`ROW`], and no route.
fn with_the_row() -> AppCommands {
    let catalog = InstalledCatalog::new(all_metadata().chain([&ROW])).expect("each id once");
    CommandRegistryBuilder::new(catalog)
        .build()
        .expect("no route")
}

/// What a dispatch of [`ROW`] comes to.
fn dispatched(app: &mut Signex) -> CommandOutcome {
    app.dispatch_command_reporting(&outside(), CommandArgs::none(), None)
        .0
}

#[test]
fn dispatch_knows_a_command_by_its_installed_row() {
    let mut app = app_with(&[("a.snxsch", SHEET)]);
    assert_eq!(dispatched(&mut app), CommandOutcome::UnknownId);
    app.commands = with_the_row();
    assert_eq!(dispatched(&mut app), CommandOutcome::NoBridgeArm);
}

#[test]
fn an_edit_list_judges_a_command_by_its_installed_row() {
    let built_in = built_in_commands().expect("each id once");
    assert_eq!(
        list_refusal(&built_in, &outside()).as_deref(),
        Some("`edit_from_outside` is not a command")
    );
    assert_eq!(
        list_refusal(&with_the_row(), &outside()).as_deref(),
        Some("`edit_from_outside` has no operand form yet")
    );
}

fn logged(app: &mut Signex) -> LogRow {
    let seq = app
        .record_command(
            ROW.id,
            Map::new(),
            LogOutcome::Ok(None),
            Duration::ZERO,
            LogSource::Gui { window: None },
            None,
        )
        .expect("logging");
    let row = app.ui_state.command_log.log.row(seq);
    row.expect("the row just logged").clone()
}

#[test]
fn the_command_log_names_a_command_by_its_installed_row() {
    let mut app = app_with(&[("a.snxsch", SHEET)]);
    let unknown = logged(&mut app);
    assert_eq!(unknown.label, ROW.id);
    assert!(!unknown.undoable);
    app.commands = with_the_row();
    let known = logged(&mut app);
    assert_eq!(known.label, ROW.label_in(&app.ui_state.i18n));
    assert!(known.undoable);
}

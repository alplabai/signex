//! An edit list looks its handlers up in the registry the app holds
//! (ADR-0006, "The registry is open at construction").

use iced::Task;
use serde_json::{Value, json};
use signex_engine::Command;
use signex_types::schematic::{SelectedItem, SelectedKind};

use super::apply::apply_edits;
use super::preview::preview_edits;
use crate::app::Signex;
use crate::app::command::operand_handlers::OperandHandler;
use crate::app::command::queries::tests::{WIRE_A, app_with, path, uid};
use crate::app::command::{CommandArgs, CommandOutcome, Ran};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;
use crate::app::state::command_registry::CommandRegistryBuilder;
use crate::app::state::commands::{
    AskedAs, CommandCall, CommandPlan, CoreHandler, PlanRefusal, RunShown, SheetAnswer, SheetPlan,
};
use crate::command::catalog::{
    CommandFlags, CommandMetadata, InstalledCatalog, Operand, OperandKind, all_metadata,
    built_in_catalog,
};
use crate::keymap::AppCommandId;

const SHEET: &str = "registered-edit.snxsch";

fn deletes_wire_a(app: &mut Signex, _: &CommandArgs) -> Ran {
    let items = vec![SelectedItem::new(uid(WIRE_A), SelectedKind::Wire)];
    assert!(app.apply_engine_command(Command::DeleteSelection { items }, false, false));
    (CommandOutcome::Ran, Task::none())
}

fn has_wire_a(app: &Signex) -> bool {
    let wires = &app.document_state.engines[&path(SHEET)].document().wires;
    wires.iter().any(|wire| wire.uuid == uid(WIRE_A))
}

/// Run `command` (`apply_edits` or `preview_edits`) with one `edit`.
fn run_list(app: &mut Signex, command: &str, edit: &str) -> Value {
    let id = AppCommandId::new(command).expect("a valid id");
    let revision = app.document_state.engines[&path(SHEET)].revision();
    let operands = [
        format!("document={}", path(SHEET).display()),
        format!("expect_revision={revision}"),
        format!("edits={}", json!([{ "id": edit }])),
    ];
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&id, &refs).expect("operands parse");
    match app.run_operands_settled(&id, &args).0 {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("{command} was not answered: {other:?}"),
    }
}

/// The plan of the same edit, for the core.
fn plans_to_delete_wire_a(
    _: &DocumentState,
    _: &CommandCall,
    _: &OperandValues,
) -> Result<CommandPlan, PlanRefusal> {
    let items = vec![SelectedItem::new(uid(WIRE_A), SelectedKind::Wire)];
    Ok(CommandPlan::Sheet(SheetPlan {
        sheet: path(SHEET),
        commands: vec![Command::DeleteSelection { items }],
        answer: SheetAnswer::Ran,
        shown: RunShown::COMMAND,
        asked: AskedAs::Operands,
        notices: Vec::new(),
    }))
}

/// `duplicate` is an undoable edit in the catalog with no built-in operand
/// handler, so only the app's own registry can give the list one. It is a
/// handler of the core: a preview runs no other that it does not list
/// (`OLD_HANDLERS_ON_A_COPY`).
#[test]
fn a_sheet_edit_registered_only_at_construction_runs_in_an_edit_list() {
    let mut app = app_with(&[(SHEET, 300)]);
    let table: [(&'static str, OperandHandler); 2] = [
        ("apply_edits", apply_edits),
        ("preview_edits", preview_edits),
    ];
    app.commands = CommandRegistryBuilder::new(built_in_catalog())
        .handlers(table)
        .core([("duplicate", CoreHandler::new(plans_to_delete_wire_a))])
        .build()
        .expect("each id once");

    let previewed = run_list(&mut app, "preview_edits", "duplicate");
    assert_eq!(previewed["previewed"], json!(true), "{previewed}");
    assert!(has_wire_a(&app), "a preview leaves the sheet as it was");

    let applied = run_list(&mut app, "apply_edits", "duplicate");
    assert_eq!(applied["changed"], json!(true), "{applied}");
    assert!(!has_wire_a(&app), "the registered handler ran");
}

/// An edit whose installed row declares a `document` gets the list's own.
#[test]
fn an_edit_list_fills_in_the_document_an_installed_row_declares() {
    static ROW: CommandMetadata = CommandMetadata {
        id: "edit_the_named_sheet",
        category: "edit",
        flags: CommandFlags::MUTATES,
        operands: &[Operand {
            name: "document",
            kind: OperandKind::Document,
            required: true,
        }],
        ..CommandMetadata::DEFAULT
    };
    let mut app = app_with(&[(SHEET, 300)]);
    let catalog = InstalledCatalog::new(all_metadata().chain([&ROW])).expect("each id once");
    let table: [(&'static str, OperandHandler); 2] =
        [("apply_edits", apply_edits), (ROW.id, deletes_wire_a)];
    app.commands = CommandRegistryBuilder::new(catalog)
        .handlers(table)
        .build()
        .expect("each id once");

    let applied = run_list(&mut app, "apply_edits", ROW.id);
    assert_eq!(applied["changed"], json!(true), "{applied}");
    assert!(!has_wire_a(&app), "the edit ran on the list's sheet");
}

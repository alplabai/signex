//! The operands, `describe` and "did you mean" of a command row only the
//! app's own registry holds (ADR-0006, "The registry is open at
//! construction"). The agent refusal and the keymap warning check their
//! suggestion beside their own tests.

use std::sync::Arc;

use serde_json::json;
use signex_i18n_ids::command_ids;

use super::operands::{OperandError, missing_headless_operand};
use super::queries::tests::{SHEET, answer, app_with, refusal};
use super::{CommandArgs, CommandOutcome, OperandValue, RequestOutcome, built_in_commands};
use crate::app::Signex;
use crate::app::command::AppCommands;
use crate::app::core::call_context::CallContext;
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;
use crate::app::state::command_registry::CommandRegistryBuilder;
use crate::app::state::commands::{CommandCall, CommandPlan, CoreHandler, PlanRefusal};
use crate::app::state::queries::{CoreQuery, QueryAnswer};
use crate::command::catalog::{
    CommandFlags, CommandMetadata, InstalledCatalog, Operand, OperandKind, all_metadata,
    built_in_rows,
};
use crate::keymap::AppCommandId;
use crate::keymap::capability::Capability;

static ROW: CommandMetadata = CommandMetadata {
    id: "greet_from_outside",
    category: "query",
    label: command_ids::CMD_DUPLICATE,
    flags: CommandFlags::RUNS_HEADLESS,
    capability: Some(Capability::Read),
    operands: &[
        Operand {
            name: "name",
            kind: OperandKind::Text,
            required: true,
        },
        Operand {
            name: "loud",
            kind: OperandKind::Bool,
            required: false,
        },
    ],
    ..CommandMetadata::DEFAULT
};

const TYPO: &str = "greet_from_outsde";
const SUGGESTION: &str = "unknown command `greet_from_outsde`; did you mean `greet_from_outside`?";

fn outside() -> AppCommandId {
    AppCommandId::new(ROW.id).expect("a valid id")
}

fn greets(_: &DocumentState, _: &CallContext<()>, operands: &OperandValues) -> QueryAnswer {
    let Some(OperandValue::Text(name)) = operands.get("name") else {
        return Err("no name".to_string().into());
    };
    Ok(json!({ "hello": name }).into())
}

/// The built-in rows and [`ROW`], with `queries` as the only routes.
fn registry(queries: &[(&'static str, CoreQuery)]) -> AppCommands {
    let catalog = InstalledCatalog::new(all_metadata().chain([&ROW])).expect("each id once");
    CommandRegistryBuilder::new(catalog)
        .queries(queries.iter().copied())
        .build()
        .expect("each id once")
}

fn app_with_the_row(queries: &[(&'static str, CoreQuery)]) -> Signex {
    let mut app = app_with(&[("a.snxsch", SHEET)]);
    app.commands = registry(queries);
    app
}

#[test]
fn operands_are_read_by_the_installed_row() {
    let app = app_with_the_row(&[]);
    let args = app
        .parse_operands(&outside(), &["name=Ada", "loud=true"])
        .expect("the row declares both");
    assert_eq!(
        args.operand("name"),
        Some(&OperandValue::Text("Ada".into()))
    );
    assert_eq!(args.operand("loud"), Some(&OperandValue::Bool(true)));
    assert_eq!(
        app.parse_operands(&outside(), &["loud=true"]),
        Err(OperandError::Missing {
            command: ROW.id.into(),
            operand: "name".into()
        })
    );
}

/// Without the row the id declares no operand.
#[test]
fn a_command_that_is_not_installed_takes_no_operand() {
    let app = app_with(&[("a.snxsch", SHEET)]);
    assert_eq!(
        app.parse_operands(&outside(), &["name=Ada"]),
        Err(OperandError::Unknown {
            command: ROW.id.into(),
            operand: "name".into()
        })
    );
}

#[test]
fn a_query_is_refused_without_the_operand_its_installed_row_requires() {
    let mut app = app_with_the_row(&[(ROW.id, CoreQuery::new(greets))]);
    let none = CommandArgs::none();
    let (outcome, _task) = app.run_query(&outside(), &none).expect("a query");
    assert_eq!(
        outcome,
        CommandOutcome::disabled("`greet_from_outside` needs the operand `name`")
    );
    let args = app
        .parse_operands(&outside(), &["name=Ada"])
        .expect("operands parse");
    let (outcome, _task) = app.run_query(&outside(), &args).expect("a query");
    assert_eq!(outcome, CommandOutcome::Answered(json!({ "hello": "Ada" })));
}

#[test]
fn a_headless_run_asks_for_the_operand_the_installed_row_requires() {
    let commands = registry(&[]);
    assert_eq!(
        missing_headless_operand(commands.catalog(), &outside()),
        Some("name")
    );
    assert_eq!(missing_headless_operand(built_in_rows(), &outside()), None);
}

/// Where the one shared `catalog` lives.
fn address(catalog: &Arc<InstalledCatalog>) -> String {
    format!("{:p}", Arc::as_ptr(catalog))
}

fn names_its_catalog(_: &DocumentState, call: &CallContext<()>, _: &OperandValues) -> QueryAnswer {
    Ok(json!(address(&call.catalog)).into())
}

fn refuses_by_its_catalog(
    _: &DocumentState,
    call: &CommandCall,
    _: &OperandValues,
) -> Result<CommandPlan, PlanRefusal> {
    Err(address(&call.catalog).into())
}

/// A call shares the catalog of the app's registry and is given no copy: the
/// call of a query, and the one the router makes for a command.
#[test]
fn a_call_carries_the_registry_s_own_catalog() {
    let mut app = app_with_the_row(&[(ROW.id, CoreQuery::new(names_its_catalog))]);
    let args = app
        .parse_operands(&outside(), &["name=Ada"])
        .expect("operands parse");
    let shared = address(app.commands.catalog());
    let (asked, _task) = app.run_query(&outside(), &args).expect("a query");
    assert_eq!(asked, CommandOutcome::Answered(json!(shared)));

    let catalog = InstalledCatalog::new([&ROW]).expect("one row");
    app.commands = CommandRegistryBuilder::new(catalog)
        .core([(ROW.id, CoreHandler::new(refuses_by_its_catalog))])
        .build()
        .expect("one id");
    let shared = address(app.commands.catalog());
    let (ran, _task) = app.run_operands(&outside(), &args);
    assert_eq!(ran, CommandOutcome::disabled(shared));
}

#[test]
fn describe_answers_for_an_installed_row() {
    let built_in = built_in_commands().expect("each id once");
    let describe = built_in.core_read("describe").expect("a core query");
    let mut app = app_with_the_row(&[("describe", describe)]);

    let described = answer(&mut app, "describe", &["command=greet_from_outside"]);
    assert_eq!(described["id"], ROW.id);
    assert_eq!(described["input_schema"]["required"], json!(["name"]));
    assert!(described["input_schema"]["properties"]["loud"].is_object());

    let typo = format!("command={TYPO}");
    assert_eq!(refusal(&mut app, "describe", &[&typo]), SUGGESTION);

    app.commands = built_in;
    let unknown = refusal(&mut app, "describe", &["command=greet_from_outside"]);
    assert_eq!(unknown, "unknown command `greet_from_outside`");
}

#[test]
fn an_unknown_id_is_answered_with_a_close_installed_id() {
    let refused = |catalog: &InstalledCatalog| {
        RequestOutcome::of(catalog, TYPO, CommandOutcome::UnknownId)
            .into_verdict()
            .1
    };
    assert_eq!(
        refused(registry(&[]).catalog()).as_deref(),
        Some(SUGGESTION)
    );
    assert_eq!(
        refused(built_in_rows()).as_deref(),
        Some("unknown command `greet_from_outsde`")
    );
    // The readings a caller outside the crate has.
    let app = app_with_the_row(&[]);
    let typed = app.request_outcome(TYPO, CommandOutcome::UnknownId);
    assert_eq!(typed.into_verdict().1.as_deref(), Some(SUGGESTION));
    let (_, reason, _) = app.outcome_verdict(TYPO, CommandOutcome::UnknownId, None);
    assert_eq!(reason.as_deref(), Some(SUGGESTION));
}

//! What an extension installs reaches the one registry the app runs by, end
//! to end (ADR-0006, "The registry is open at construction"): a command and
//! a query run by their own handlers, are described and logged by their own
//! rows, and a set that comes late installs nothing. A set that breaks a rule
//! is in `registry_refusal_tests`, admission of these rows in
//! `app/agent/tests/installed_row_admission.rs`, and what the agent socket is
//! told in `app/agent/tests/extension_discovery.rs`.

use std::sync::Arc;

use serde_json::{Value, json};
use signex_i18n::MessageId;
use signex_i18n_ids::UserText;

use super::test_extension::sample_host;
use super::{
    CommandFlags, CommandMetadata, Extension, ExtensionHost, ExtensionPoints, Operand, OperandKind,
    OperandValue, QueryInput, Translatable,
};
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::command::catalog::all_metadata;
use crate::headless::InstalledCommands;
use crate::keymap::AppCommandId;
use crate::panels::command_log::{LogRow, LogSource};

const fn own(id: &'static str) -> MessageId {
    match MessageId::extension(id) {
        Some(id) => id,
        None => panic!("an extension message id"),
    }
}

const MESSAGES: &str = "\
ext-sample-say-hello = Say hello
ext-sample-look = Look around
ext-sample-ask = Ask by name
ext-sample-count = Count the answers
";

/// A command that changes nothing on screen.
static SAY_HELLO: CommandMetadata = CommandMetadata {
    id: "ext.sample.say_hello",
    category: "sample",
    label: own("ext-sample-say-hello"),
    flags: CommandFlags::RUNS_HEADLESS,
    ..CommandMetadata::DEFAULT
};
/// A command of the `view` category, as the built-in view commands are.
static LOOK: CommandMetadata = CommandMetadata {
    id: "ext.sample.look",
    category: "view",
    label: own("ext-sample-look"),
    flags: CommandFlags::GUI_ONLY,
    ..CommandMetadata::DEFAULT
};
/// A query that takes the operand `name`.
static ASK: CommandMetadata = CommandMetadata {
    id: "ext.sample.ask",
    category: "query",
    label: own("ext-sample-ask"),
    flags: CommandFlags::RUNS_HEADLESS,
    operands: &[Operand {
        name: "name",
        kind: OperandKind::Text,
        required: true,
    }],
    ..CommandMetadata::DEFAULT
};
/// A query that takes nothing.
static COUNT: CommandMetadata = CommandMetadata {
    id: "ext.sample.count",
    category: "query",
    label: own("ext-sample-count"),
    flags: CommandFlags::RUNS_HEADLESS,
    ..CommandMetadata::DEFAULT
};

/// The rows of [`host`], in the order the registry takes them.
pub(crate) static ROWS: [&CommandMetadata; 4] = [&SAY_HELLO, &LOOK, &ASK, &COUNT];

/// What the sample's commands send; it does nothing with it.
#[derive(Debug)]
struct Said;

/// The answer to [`ASK`], or why there is none: it knows nobody called Bob.
fn greeted(args: &CommandArgs) -> Result<Value, Translatable> {
    match args.operand("name") {
        Some(OperandValue::Text(name)) if name != "Bob" => Ok(json!({ "hello": name })),
        _ => Err(nobody()),
    }
}

/// The query's own refusal.
fn nobody() -> Translatable {
    Translatable::verbatim(UserText::new("nobody of that name"))
}

struct Sample;

impl Extension for Sample {
    fn name(&self) -> &str {
        "sample"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        points.messages.add("en-US", MESSAGES).expect("messages");
        let commands = &mut points.commands;
        let added = [
            commands.add(&SAY_HELLO, |_| Ok(Said)),
            commands.add(&LOOK, |_| Ok(Said)),
            commands.add_query(&ASK, QueryInput::RowOperands, greeted),
            commands.add_query(&COUNT, QueryInput::Empty, |_| Ok(json!({ "count": 2 }))),
        ];
        assert!(added.iter().all(Result::is_ok), "{added:?}");
    }
}

/// An extension with [`ROWS`], ready for an app.
pub(crate) fn host() -> ExtensionHost {
    ExtensionHost::install(vec![Box::new(Sample)]).expect("the sample installs")
}

fn app() -> Signex {
    Signex::new().0.with_extensions(host())
}

fn id(name: &str) -> AppCommandId {
    AppCommandId::new(name).expect("a valid id")
}

/// What a headless run of `name` with `operands` comes to.
fn headless(app: &mut Signex, name: &str, operands: &[&str]) -> CommandOutcome {
    let args = (app.parse_operands(&id(name), operands)).expect("operands");
    app.run_headless_command_in_test(&id(name), args).0
}

/// What a key, a palette row or a menu row that names `name` comes to.
fn in_a_window(app: &mut Signex, name: &str) -> CommandOutcome {
    app.dispatch_command_reporting(&id(name), CommandArgs::none(), None)
        .0
}

fn refused(reason: &str) -> CommandOutcome {
    CommandOutcome::disabled(reason)
}

/// The rows of the app are the built-in ones, then the extension's, and each
/// surface that needs a row finds that same one.
#[test]
fn what_an_extension_adds_joins_the_built_in_rows() {
    let app = app();
    let rows: Vec<_> = app.commands.catalog().rows().collect();
    let expected: Vec<_> = all_metadata().chain(ROWS).collect();
    assert_eq!(rows, expected);
    for row in ROWS {
        assert!(app.commands.route(row.id).is_some(), "{}", row.id);
        let found = app.command_metadata(&id(row.id)).expect("a row");
        assert!(std::ptr::eq(found, row), "{}", row.id);
        let is_query = [&ASK, &COUNT].iter().any(|query| query.id == row.id);
        assert_eq!(app.is_query_command(&id(row.id)), is_query, "{}", row.id);
    }
}

/// `signex-cli` asks its app, which has no extension: each built-in id has
/// there the row and the kind the built-in commands give it.
#[test]
fn an_app_without_extensions_answers_by_the_built_in_commands() {
    let app = Signex::new().0;
    let built_in = InstalledCommands::built_in().expect("each id once");
    for row in all_metadata() {
        let command = id(row.id);
        assert_eq!(app.command_metadata(&command), Some(row));
        let is_query = built_in.is_query(&command);
        assert_eq!(app.is_query_command(&command), is_query, "{}", row.id);
    }
    assert_eq!(app.command_metadata(&id(ASK.id)), None);
    assert!(!app.is_query_command(&id(ASK.id)));
}

#[test]
fn an_extension_command_runs_through_the_app_s_registry() {
    let mut app = app();
    assert_eq!(in_a_window(&mut app, SAY_HELLO.id), CommandOutcome::Ran);
    assert_eq!(headless(&mut app, SAY_HELLO.id, &[]), CommandOutcome::Ran);
    assert_eq!(in_a_window(&mut app, LOOK.id), CommandOutcome::Ran);
}

#[test]
fn an_extension_query_answers_a_headless_run_from_its_operands() {
    let mut app = app();
    assert_eq!(
        headless(&mut app, ASK.id, &["name=Ada"]),
        CommandOutcome::Answered(json!({ "hello": "Ada" }))
    );
    assert_eq!(
        headless(&mut app, COUNT.id, &[]),
        CommandOutcome::Answered(json!({ "count": 2 }))
    );
    // Its own refusal is kept, and a missing operand never reaches it.
    assert_eq!(
        headless(&mut app, ASK.id, &["name=Bob"]),
        CommandOutcome::Disabled { reason: nobody() }
    );
    let (outcome, _task) = app.run_headless_command_in_test(&id(ASK.id), CommandArgs::none());
    assert_eq!(
        outcome,
        refused("`ext.sample.ask` needs the operand `name`")
    );
}

/// A query that takes nothing takes nothing: an operand is refused by name.
#[test]
fn a_query_declared_empty_refuses_an_operand() {
    let app = app();
    let error = (app.parse_operands(&id(COUNT.id), &["name=Ada"])).expect_err("no operand");
    assert!(error.to_string().contains("name"), "{error}");
}

#[test]
fn an_extension_query_is_not_run_from_a_window() {
    let mut app = app();
    for query in [&ASK, &COUNT] {
        let reason = format!(
            "`{}` is for agents and the CLI: it answers with data",
            query.id
        );
        assert_eq!(in_a_window(&mut app, query.id), refused(&reason));
    }
}

/// The input schema of `name`, as a headless `describe` gives it.
fn input_schema(app: &mut Signex, name: &str) -> Value {
    let operand = format!("command={name}");
    match headless(app, "describe", &[&operand]) {
        CommandOutcome::Answered(answer) => answer["input_schema"].clone(),
        other => panic!("{name} is not described: {other:?}"),
    }
}

/// `describe` makes the input schema of a query from what it declared.
#[test]
fn describe_gives_the_input_an_extension_query_declared() {
    let mut app = app();
    let ask = input_schema(&mut app, ASK.id);
    assert_eq!(ask["required"], json!(["name"]));
    assert!(ask["properties"]["name"].is_object(), "{ask}");
    let count = input_schema(&mut app, COUNT.id);
    assert_eq!(count["properties"], json!({}));
    assert_eq!(count["additionalProperties"], json!(false));
}

/// How often Messages said since `after` that `sample` came late.
fn late_warnings(after: Option<u64>) -> usize {
    let said = crate::diagnostics::entries_since(after).entries;
    let of_this = |text: &str| text.contains("not installed") && text.contains("sample");
    said.iter().filter(|row| of_this(&row.message)).count()
}

/// An app that never got a set fixes it, empty, with the first thing it
/// serves: a query, a command or a request.
#[test]
fn an_app_that_has_served_anything_takes_no_extensions() {
    let serve: [fn(&mut Signex); 3] = [
        |app| drop(headless(app, "list_documents", &[])),
        |app| {
            // No file is there; the path is absolute on every OS.
            let sheet = std::env::temp_dir().join("signex-no-such-sheet.snxsch");
            let document = format!("document={}", sheet.display());
            drop(headless(app, "undo", &[&document]));
        },
        |app| drop(app.dispatch_command(&id("undo"), CommandArgs::none(), None)),
    ];
    for (case, serve) in serve.into_iter().enumerate() {
        let mut app = Signex::new().0;
        serve(&mut app);
        let before = crate::diagnostics::newest_entry_id();
        app.install_extensions(host());
        assert_eq!(late_warnings(before), 1, "case {case}");
        assert!(app.extensions().is_empty(), "case {case}");
        assert!(app.commands.row(ASK.id).is_none(), "case {case}");
    }
}

/// The set is fixed once the app has it: a later one changes nothing and is
/// said once in Messages for each call.
#[test]
fn extensions_that_come_late_change_nothing_and_are_said_once() {
    let mut app = Signex::new().0.with_extensions(ExtensionHost::default());
    let catalog = Arc::clone(app.commands.catalog());
    for _ in 0..2 {
        let before = crate::diagnostics::newest_entry_id();
        app.install_extensions(sample_host().0);
        assert_eq!(late_warnings(before), 1);
    }
    assert!(Arc::ptr_eq(app.commands.catalog(), &catalog));
    assert!(app.extensions().is_empty());
    assert!(app.extensions().panels().is_empty());
    assert!(app.ui_state.extension_commands.is_empty());
    let late = super::test_extension::SAY_HELLO;
    assert!(app.commands.route(late).is_none());
    assert_eq!(in_a_window(&mut app, late), CommandOutcome::UnknownId);
}

/// The set the app has goes on as it was when another comes late.
#[test]
fn a_late_set_does_not_replace_the_installed_one() {
    let mut app = app();
    app.install_extensions(ExtensionHost::default());
    assert_eq!(app.extensions().ids().count(), 1);
    assert_eq!(in_a_window(&mut app, SAY_HELLO.id), CommandOutcome::Ran);
}

/// The newest row of the Command Log.
fn logged(app: &Signex) -> LogRow {
    let newest = app.ui_state.command_log.log.rows().next_back();
    newest.expect("a row").clone()
}

/// The Command Log says the extension's name and the command's own label,
/// and keeps the id the command ran by.
#[test]
fn the_command_log_names_an_extension_command_and_keeps_its_id() {
    let mut app = app();
    assert_eq!(in_a_window(&mut app, SAY_HELLO.id), CommandOutcome::Ran);
    let row = logged(&app);
    assert_eq!(row.label, "sample: Say hello");
    assert_eq!(row.command, SAY_HELLO.id);
    assert_eq!(
        row.source,
        LogSource::Extension {
            name: "sample".into()
        }
    );
    assert!(!row.view_only);
    let log = &app.ui_state.command_log.log;
    let line = log.to_jsonl();
    let saved: Value = serde_json::from_str(line.trim_end()).expect("one JSON line");
    assert_eq!(saved["id"], SAY_HELLO.id);
    assert_eq!(log.visible().len(), 1);
}

/// An extension's command that only changes the view is hidden as a built-in
/// one is, until the view commands are shown.
#[test]
fn an_extension_view_command_is_hidden_in_the_command_log() {
    let mut app = app();
    assert_eq!(in_a_window(&mut app, LOOK.id), CommandOutcome::Ran);
    assert!(logged(&app).view_only);
    let log = &mut app.ui_state.command_log.log;
    assert!(log.visible().is_empty());
    log.show_view_commands = true;
    let shown: Vec<&str> = (log.visible().iter())
        .map(|row| row.label.as_str())
        .collect();
    assert_eq!(shown, ["sample: Look around"]);
}

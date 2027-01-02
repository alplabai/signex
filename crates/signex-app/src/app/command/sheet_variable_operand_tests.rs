//! `set_sheet_variable` from operands (the CLI and agent path) and from the
//! Sheet Variables rows in Properties: one call, one engine edit and one undo
//! step each, the same sheet either way.

use std::path::Path;

use signex_i18n::RenderTranslatable;

use signex_types::schematic::SchematicSheet;

use super::{CommandArgs, CommandOutcome};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::{Message, Signex};
use crate::dock::DockMessage;
use crate::keymap::AppCommandId;
use crate::panels::{PanelMsg, SheetVariableMsg};

fn app_in(dir: &Path) -> Signex {
    let (mut app, _task) = Signex::new();
    add_sheet_with(
        &mut app,
        &dir.join("main.snxsch"),
        SchematicSheet::default(),
    );
    app
}

fn run(app: &mut Signex, operands: &[&str]) -> CommandOutcome {
    let id = AppCommandId::new("set_sheet_variable").expect("a catalog id");
    let args = CommandArgs::parse_operands(&id, operands).expect("operands");
    app.run_operands_settled(&id, &args).0
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

fn variables(app: &Signex) -> Vec<(String, String)> {
    let engine = app.document_state.active_engine().expect("engine");
    let vars = &engine.document().variables;
    vars.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
}

fn undo(app: &mut Signex) {
    let undo = AppCommandId::new("undo").expect("id");
    let _ = app.dispatch_command_reporting(&undo, CommandArgs::none(), None);
}

fn panel(app: &mut Signex, edit: SheetVariableMsg) {
    let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::SheetVariables(
        edit,
    ))));
}

#[test]
fn the_command_sets_and_removes_a_variable_one_undo_step_each() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    let CommandOutcome::Answered(answer) = run(&mut app, &["name=GAIN", "value== 2 * 3"]) else {
        panic!("not answered");
    };
    assert_eq!(answer["value"], "= 2 * 3");
    assert_eq!(variables(&app), [pair("GAIN", "= 2 * 3")]);
    assert!(matches!(
        run(&mut app, &["name=GAIN", "remove=true"]),
        CommandOutcome::Answered(_)
    ));
    assert!(variables(&app).is_empty());
    undo(&mut app);
    assert_eq!(variables(&app), [pair("GAIN", "= 2 * 3")]);
    undo(&mut app);
    assert!(variables(&app).is_empty());
}

#[test]
fn the_command_and_the_panel_leave_the_same_sheet() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut by_command = app_in(dir.path());
    run(&mut by_command, &["name=VDD", "value=3.3"]);
    let other = tempfile::tempdir().expect("tempdir");
    let mut by_panel = app_in(other.path());
    panel(&mut by_panel, SheetVariableMsg::NewNameTyped("VDD".into()));
    panel(&mut by_panel, SheetVariableMsg::Added);
    panel(
        &mut by_panel,
        SheetVariableMsg::ValueTyped {
            name: "VDD".into(),
            text: "3.3".into(),
        },
    );
    panel(
        &mut by_panel,
        SheetVariableMsg::ValueSubmitted("VDD".into()),
    );
    assert_eq!(variables(&by_command), variables(&by_panel));
    assert_eq!(variables(&by_command), [pair("VDD", "3.3")]);
}

#[test]
fn a_bad_name_an_unknown_removal_and_remove_with_a_value_are_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    for (operands, needle) in [
        (vec!["name=2bad", "value=1"], "not a variable name"),
        (vec!["name=NONE", "remove=true"], "has no variable"),
        (vec!["name=X", "value=1", "remove=true"], "takes no `value`"),
    ] {
        let reason = refusal(run(&mut app, &operands));
        assert!(reason.contains(needle), "{operands:?}: {reason}");
    }
    assert!(variables(&app).is_empty());
}

/// #2684, Caner (2026-11-27): a new variable named `pi` is refused, from the
/// command and from the Add row, with the reason in Messages; the table is
/// left as it was and the typed name stays to be corrected.
#[test]
fn a_new_variable_named_pi_is_refused_and_the_table_is_unchanged() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    let reason = refusal(run(&mut app, &["name=pi", "value=3"]));
    assert!(reason.contains("constant in expressions"), "{reason}");
    assert!(variables(&app).is_empty());

    let said = "Sheet variable 'pi' was not added: `pi` is a constant in expressions";
    // The panel's edits are handled in `update`, on this thread.
    let caught = crate::test_scope::OwnLines::begin();
    panel(&mut app, SheetVariableMsg::NewNameTyped("pi".into()));
    panel(&mut app, SheetVariableMsg::Added);
    assert_eq!(caught.count(said), 1);
    assert!(variables(&app).is_empty());
    let sheet = app.document_state.active_path.clone().expect("a sheet");
    let typed = app.document_view.drafts.sheet_variable_text(&sheet, None);
    assert_eq!(typed.as_deref(), Some("pi"), "the refused name stays typed");

    // `PI` and `pin` are not the constant.
    run(&mut app, &["name=PI", "value=3"]);
    run(&mut app, &["name=pin", "value=1"]);
    assert_eq!(variables(&app), [pair("PI", "3"), pair("pin", "1")]);
}

/// #2684, Caner (2026-11-27): a `pi` the sheet already has is not dropped:
/// its value can still be changed and it can be removed.
#[test]
fn a_pi_variable_the_sheet_already_has_stays_editable() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _task) = Signex::new();
    let sheet = SchematicSheet {
        variables: [pair("pi", "3")].into_iter().collect(),
        ..SchematicSheet::default()
    };
    add_sheet_with(&mut app, &dir.path().join("main.snxsch"), sheet);
    assert!(matches!(
        run(&mut app, &["name=pi", "value=4"]),
        CommandOutcome::Answered(_)
    ));
    assert_eq!(variables(&app), [pair("pi", "4")]);
    assert!(matches!(
        run(&mut app, &["name=pi", "remove=true"]),
        CommandOutcome::Answered(_)
    ));
    assert!(variables(&app).is_empty());
}

/// Another sheet in view: the variable, and the line about an expression
/// that does not evaluate, are those of the named sheet.
#[test]
fn a_variable_set_on_a_named_sheet_is_reported_for_that_sheet() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (named, front) = (dir.path().join("main.snxsch"), dir.path().join("f.snxsch"));
    let mut app = app_in(dir.path());
    add_sheet_with(&mut app, &front, SchematicSheet::default());
    let caught = crate::test_scope::OwnLines::begin();
    let said = |sheet: &Path| caught.count(&format!("{}: ", sheet.display()));

    let document = format!("document={}", named.display());
    let outcome = run(&mut app, &["name=GAIN", "value== NOWHERE * 2", &document]);

    assert!(matches!(outcome, CommandOutcome::Answered(_)));
    let set = &app.document_state.engines[&named].document().variables;
    assert_eq!(set.get("GAIN").map(String::as_str), Some("= NOWHERE * 2"));
    assert!(variables(&app).is_empty(), "the sheet in view");
    assert_eq!((said(&named), said(&front)), (1, 0));
}

/// The same value again says nothing and leaves no undo step; the answer names
/// every variable of the sheet, and the value is trimmed.
#[test]
fn a_variable_set_to_what_it_is_says_nothing_and_leaves_no_step() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    run(&mut app, &["name=VDD", "value=3.3"]);
    // The command runs with the app, on this thread.
    let caught = crate::test_scope::OwnLines::begin();
    for _ in 0..2 {
        let set = run(&mut app, &["name= GAIN ", "value= = NOWHERE * 2 "]);
        let CommandOutcome::Answered(answer) = set else {
            panic!("not answered: {set:?}");
        };
        let expected = serde_json::json!({
            "name": "GAIN",
            "value": "= NOWHERE * 2",
            "variables": { "GAIN": "= NOWHERE * 2", "VDD": "3.3" },
        });
        assert_eq!(answer, expected);
        assert_eq!(caught.count("Sheet variable 'GAIN'"), 1);
    }
    undo(&mut app);
    assert_eq!(variables(&app), [pair("VDD", "3.3")]);

    // A removed variable answers no value.
    let CommandOutcome::Answered(removed) = run(&mut app, &["name=VDD", "remove=true"]) else {
        panic!("not answered");
    };
    assert_eq!(
        removed,
        serde_json::json!({ "name": "VDD", "value": null, "variables": {} })
    );
}

fn pair(name: &str, value: &str) -> (String, String) {
    (name.to_string(), value.to_string())
}

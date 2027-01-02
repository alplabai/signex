//! What the four commands that edit a checklist's items answer, refuse and
//! leave alone (#2326): the answer is the one of `project_checklist`, the
//! refusals come in one order, an edit is stamped with the host's day and the
//! person, and neither the tab nor the sheet named is touched.

use serde_json::{Value, json};
use signex_engine::Command;
use signex_i18n::RenderTranslatable;
use signex_types::project::{ChecklistProblem, ChecklistTemplate, write_project};

use super::ChecklistMsg;
use super::library_tests::app_as_jberg;
use super::tests::{answer, app, dirty, items, refusal, send, settle, start, tab, undo};
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::app::handlers::menu::export::tests::exit_fixtures::fixture_noon;
use crate::app::handlers::menu::export::tests::{app_workspace, open_with, sheet_with_net};
use crate::keymap::AppCommandId;

const ADD: &str = "project_add_checklist_item";
const SET: &str = "project_set_checklist_item";
const STATE: &str = "project_set_checklist_state";
const REMOVE: &str = "project_remove_checklist_item";

/// Each command with operands it takes on a checklist whose first item is 1.
const TAKEN: [(&str, &[&str]); 4] = [
    (ADD, &["stage=layout", "text=Panel rails"]),
    (SET, &["item=1", "field=owner", "value=jb"]),
    (STATE, &["item=1", "state=done"]),
    (REMOVE, &["item=1"]),
];

/// Why `id` is refused with `operands` once `missing` are taken out of them.
pub(super) fn refused_without(
    app: &mut Signex,
    id: &str,
    operands: &[&str],
    missing: &[&str],
) -> String {
    let document = format!("document={}", app.document_state.projects[0].path.display());
    let mut all = vec![document.as_str()];
    all.extend_from_slice(operands);
    let command = AppCommandId::new(id).expect("a catalog id");
    let mut args = CommandArgs::parse_operands(&command, &all).expect("the operands parse");
    for name in missing {
        args = args.without_operand(name);
    }
    match app.run_operands(&command, &args).0 {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("{id} was not refused: {other:?}"),
    }
}

/// What `project_checklist` answers now, with `changed`.
pub(super) fn read_with_changed(app: &mut Signex, changed: bool) -> Value {
    let mut read = answer(app, "project_checklist", &[]);
    read["changed"] = json!(changed);
    read
}

/// Each edit answers the whole checklist with the results of the last run,
/// and whether it changed; the add also names its item.
#[test]
fn an_edit_answers_the_checklist_as_it_reads_after_it() {
    let (mut app, id, _dir) = app_as_jberg();
    start(&mut app, id, ChecklistTemplate::PrototypeBuild);
    let checks = send(&mut app, id, ChecklistMsg::RunPressed);
    settle(&mut app, checks);

    for (command, operands) in TAKEN {
        let edited = answer(&mut app, command, operands);
        let mut read = read_with_changed(&mut app, true);
        if command == ADD {
            read["item"] = json!("7");
        }
        assert_eq!(edited, read, "{command}");
        assert!(edited["last_run"].is_string(), "{command}");
        assert_eq!(edited["user"], "j.berg", "{command}");
    }
}

#[test]
fn an_edit_that_changes_nothing_answers_so_and_records_no_step() {
    let (mut app, id, _dir) = app_as_jberg();
    start(&mut app, id, ChecklistTemplate::PrototypeBuild);

    let same_state = answer(&mut app, STATE, &["item=1", "state=open"]);
    assert_eq!(same_state, read_with_changed(&mut app, false));
    let same_stage = answer(&mut app, SET, &["item=1", "field=stage", "value=schematic"]);
    assert_eq!(same_stage, read_with_changed(&mut app, false));

    assert!(undo(&mut app, id, true), "the start");
    assert!(items(&app).is_empty(), "no step came after it");
}

/// A project without a checklist gets one from an add; the other three find
/// no item.
#[test]
fn only_an_add_starts_a_checklist() {
    let (mut app, _id, _dir) = app();
    for (command, operands) in [TAKEN[1], TAKEN[2], TAKEN[3]] {
        let why = refusal(&mut app, command, operands);
        assert!(!why.is_empty(), "{command}");
        assert!(!dirty(&app), "{command}");
    }

    let added = answer(&mut app, ADD, &["stage=layout", "text=Panel rails"]);
    assert_eq!(added["item"], "1");
    assert_eq!(added["template"], Value::Null);
    assert!(dirty(&app));
}

/// The project is judged first, then the operands in the order they are
/// written, then what the checklist holds.
#[test]
fn a_refused_edit_names_the_first_thing_that_is_wrong() {
    let (mut app, id, _dir) = app();
    start(&mut app, id, ChecklistTemplate::PrototypeBuild);
    let before = items(&app);
    let needs = |name: &str, what: &str| format!("needs the operand `{name}`: {what}");
    let stages = "schematic, layout or fabrication";
    let fields = "title, stage, owner, link or notes";
    let states = "open, done or waived";

    for (command, operands) in TAKEN {
        let names: Vec<&str> = (operands.iter())
            .filter_map(|operand| operand.split_once('='))
            .map(|(name, _)| name)
            .collect();
        let mut missing = names.clone();
        missing.push("document");
        assert_eq!(
            refused_without(&mut app, command, operands, &missing),
            "no project for the design checklist: needs the operand `document`: \
             the project or one of its documents",
            "{command}"
        );
        let first = match command {
            ADD => needs("stage", stages),
            _ => needs("item", "an item id"),
        };
        assert_eq!(
            refused_without(&mut app, command, operands, &names),
            first,
            "{command}"
        );
    }

    let add = ["stage=board", "text=x"];
    let set = ["item=99", "field=colour", "value=x"];
    let state = ["item=99", "state=later"];
    for (command, operands, missing, why) in [
        (ADD, &add[..], "text", needs("text", "the item's title")),
        (SET, &set[..], "field", needs("field", fields)),
        (STATE, &state[..], "state", needs("state", states)),
    ] {
        assert_eq!(
            refused_without(&mut app, command, operands, &[missing]),
            why,
            "{command}"
        );
    }
    for (command, operands, why) in [
        (ADD, &add[..], format!("`board` is no stage; {stages}")),
        (
            SET,
            &set[..],
            format!("`colour` is no checklist field; {fields}"),
        ),
        (STATE, &state[..], format!("`later` is no state; {states}")),
        (
            REMOVE,
            &["item=99"][..],
            "the design checklist has no item `99`".to_string(),
        ),
    ] {
        assert_eq!(refusal(&mut app, command, operands), why, "{command}");
    }
    assert_eq!(items(&app), before);
}

/// A field or a state that is none is refused before the hold on the project
/// file; everything the checklist itself refuses comes after it.
#[test]
fn a_held_project_file_refuses_each_edit() {
    let (host, book) = holder_host();
    let dir = tempfile::tempdir().expect("a folder");
    let app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
    let mut app = app.with_extensions(host);
    let project = &app.document_state.projects[0];
    write_project(&project.path, &project.data).expect("the project file");
    hold(&book, &project.path);

    for (command, operands) in TAKEN {
        let why = refusal(&mut app, command, operands);
        assert!(why.contains(HELD_REASON), "{command}: {why}");
    }
    let why = refusal(&mut app, ADD, &["stage=board", "text=x"]);
    assert!(why.contains(HELD_REASON), "{why}");
    let why = refusal(&mut app, SET, &["item=1", "field=colour", "value=x"]);
    assert!(why.contains("`colour`"), "{why}");
    let why = refusal(&mut app, STATE, &["item=1", "state=later"]);
    assert!(why.contains("`later`"), "{why}");

    assert!(items(&app).is_empty());
    assert!(!dirty(&app));
}

#[test]
fn an_edit_is_stamped_with_the_hosts_day_and_the_person() {
    let (mut app, _id, _dir) = app_as_jberg();
    app.configure_clock(crate::io_ports::Clock::Fixed(fixture_noon((2026, 1, 15))));
    answer(&mut app, ADD, &["stage=layout", "text=Panel rails"]);
    app.configure_clock(crate::io_ports::Clock::Fixed(fixture_noon((2026, 1, 16))));
    answer(&mut app, SET, &["item=1", "field=notes", "value=two"]);
    answer(
        &mut app,
        STATE,
        &["item=1", "state=waived", "reason=Not panelised"],
    );

    let item = items(&app)[0].clone();
    assert_eq!(item["updated"], "2026-01-16");
    assert_eq!(
        item["history"],
        json!([
            {"event": "created", "by": "j.berg", "on": "2026-01-15"},
            // The text of the notes is not repeated in the history.
            {"event": "notes", "by": "j.berg", "on": "2026-01-16"},
            {"event": "waived", "value": "Not panelised", "by": "j.berg", "on": "2026-01-16"},
        ])
    );
}

/// A command says its refusal in its answer only: the tab's own line stays
/// as it was, until the next edit made there.
#[test]
fn a_command_leaves_the_tabs_line_as_it_was() {
    let (mut app, id, _dir) = app();
    start(&mut app, id, ChecklistTemplate::PrototypeBuild);
    refusal(&mut app, REMOVE, &["item=99"]);
    assert_eq!(tab(&app, id).problem, None);

    let waive = ChecklistMsg::WaiveStarted { item: "4".into() };
    let started = send(&mut app, id, waive);
    settle(&mut app, started);
    let submitted = send(&mut app, id, ChecklistMsg::WaiveSubmitted);
    settle(&mut app, submitted);
    let shown = Some(ChecklistProblem::NeedsReason);
    assert_eq!(tab(&app, id).problem, shown);
    answer(&mut app, REMOVE, &["item=1"]);
    assert_eq!(tab(&app, id).problem, shown);

    let added = send(&mut app, id, ChecklistMsg::AddPressed);
    settle(&mut app, added);
    assert_eq!(tab(&app, id).problem, None);
}

/// A sheet that names the project is not edited: what a person types on it
/// before and after the command stays one undo step.
#[test]
fn an_edit_leaves_the_typing_run_on_the_sheet_that_names_the_project() {
    let (mut app, id, dir) = app();
    start(&mut app, id, ChecklistTemplate::PrototypeBuild);
    let sheet = dir.path().join("a.snxsch");
    let content = sheet_with_net("R1", "NET_A", &[]);
    open_with(&mut app.document_state, &sheet, content);
    let typed = |app: &mut Signex, value: &str| {
        let engine = (app.document_state.engines.get_mut(&sheet)).expect("its engine");
        let command = Command::SetSymbolField {
            symbol_id: engine.document().symbols[0].uuid,
            key: "MPN".into(),
            value: value.into(),
        };
        assert!(engine.execute(command).expect("it is typed").changed);
        engine.undo_position()
    };
    let document = format!("document={}", sheet.display());

    let begun = typed(&mut app, "R");
    for (number, (command, operands)) in TAKEN.into_iter().enumerate() {
        let id = AppCommandId::new(command).expect("a catalog id");
        let mut all = vec![document.as_str()];
        all.extend_from_slice(operands);
        let args = CommandArgs::parse_operands(&id, &all).expect("the operands parse");
        let (outcome, task) = app.run_operands(&id, &args);
        settle(&mut app, task);
        assert!(
            matches!(outcome, CommandOutcome::Answered(_)),
            "{command}: {outcome:?}"
        );
        assert_eq!(
            typed(&mut app, &format!("R{number}")),
            begun,
            "{command}: one undo step"
        );
    }
}

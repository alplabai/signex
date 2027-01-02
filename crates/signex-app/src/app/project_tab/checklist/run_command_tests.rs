//! What `project_start_checklist`, `project_reset_checklist`,
//! `project_run_checklist` and `project_checklist` answer, refuse and leave
//! alone (#2326): a start and a reset answer as the query does, a built-in
//! template is worded in the app's language, one run is made at a time, and
//! the results of the last one are in the query's answer and in the tab.

use std::sync::Arc;

use serde_json::{Value, json};
use signex_engine::Command;
use signex_i18n::{I18n, LanguagePref};
use signex_types::project::{ChecklistProblem, ChecklistTemplate, write_project};

use super::command_tests::{read_with_changed, refused_without};
use super::library_tests::{app_as_jberg, shows};
use super::tests::{answer, app, dirty, items, refusal, run, send, settle, start, tab, undo};
use super::transfer_tests::{begin, close_project};
use super::{ChecklistMsg, ChecklistRun};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::app::handlers::menu::export::tests::{app_workspace, open_with, sheet_with_net};
use crate::app::{Message, ProjectCloseChoice, ProjectMsg, Signex};
use crate::keymap::AppCommandId;

const START: &str = "project_start_checklist";
const RESET: &str = "project_reset_checklist";
const RUN: &str = "project_run_checklist";
const READ: &str = "project_checklist";
const EXPORT: &str = "project_export_checklist_csv";

const PROTOTYPE: &[&str] = &["template=prototype_build"];

/// The result of each item's link, as the query answers it.
fn results(app: &mut Signex) -> Vec<Value> {
    let read = answer(app, READ, &[]);
    let items = read["items"].as_array().expect("a started checklist");
    items.iter().map(|item| item["result"].clone()).collect()
}

fn titles(app: &Signex) -> Vec<Value> {
    items(app)
        .iter()
        .map(|item| item["title"].clone())
        .collect()
}

#[test]
fn a_start_and_a_reset_answer_the_checklist_as_it_reads_after_them() {
    let (mut app, id, _dir) = app_as_jberg();
    let started = answer(&mut app, START, PROTOTYPE);
    assert_eq!(started, read_with_changed(&mut app, true));
    assert_eq!(started["template"], "prototype_build");
    assert_eq!(started["last_run"], Value::Null);
    assert!(dirty(&app));

    assert!(matches!(run(&mut app, RUN, &[]), CommandOutcome::Ran));
    answer(&mut app, "project_remove_checklist_item", &["item=1"]);
    let reset = answer(&mut app, RESET, &[]);
    assert_eq!(reset, read_with_changed(&mut app, true));
    assert!(reset["last_run"].is_string(), "the results stay");
    assert_eq!(items(&app).len(), 6);
    assert_eq!(items(&app)[0]["history"][0]["by"], "j.berg");

    for left in [5, 6, 0] {
        assert!(undo(&mut app, id, true));
        assert_eq!(items(&app).len(), left, "one undo step each");
    }
}

#[test]
fn a_built_in_template_is_worded_in_the_apps_language() {
    let pseudo = Arc::new(I18n::new(&LanguagePref::Locale("en-XA".into())));
    let (mut english, _, _dir) = app();
    answer(&mut english, START, PROTOTYPE);

    let (mut by_tab, id, _tab_dir) = app();
    by_tab.ui_state.i18n = Arc::clone(&pseudo);
    start(&mut by_tab, id, ChecklistTemplate::PrototypeBuild);
    let (mut by_command, _, _command_dir) = app();
    by_command.ui_state.i18n = Arc::clone(&pseudo);
    answer(&mut by_command, START, PROTOTYPE);

    assert_ne!(titles(&by_command), titles(&english));
    assert_eq!(titles(&by_command), titles(&by_tab));
    // A reset words them again, in the language of the moment.
    english.ui_state.i18n = pseudo;
    answer(&mut english, RESET, &[]);
    assert_eq!(titles(&english), titles(&by_command));
}

/// The project is judged first, then the operands, then the checklist.
#[test]
fn a_refused_call_names_the_first_thing_that_is_wrong() {
    let (mut app, _id, _dir) = app();
    for (command, operands, names) in [
        (START, &["template=x"][..], &["document", "template"][..]),
        (RESET, &[][..], &["document"][..]),
        (RUN, &["item=99"][..], &["document"][..]),
    ] {
        assert_eq!(
            refused_without(&mut app, command, operands, names),
            "no project for the design checklist: needs the operand `document`: \
             the project or one of its documents",
            "{command}"
        );
    }
    let templates = "release_review, prototype_build, blank or user:<name>";
    assert_eq!(
        refused_without(&mut app, START, &["template=x"], &["template"]),
        format!("needs the operand `template`: {templates}")
    );
    let no_template = format!("`x` is no checklist template; {templates}");
    assert_eq!(refusal(&mut app, START, &["template=x"]), no_template);
    assert_eq!(
        refusal(&mut app, RESET, &[]),
        "the project has no design checklist yet"
    );
    assert_eq!(
        refusal(&mut app, RUN, &["item=1"]),
        "the design checklist has no item `1`"
    );
    assert_eq!(
        refusal(&mut app, READ, &["filter=late"]),
        "`late` is no filter; all, open, done, waived or mine"
    );
    assert!(!dirty(&app));

    answer(&mut app, START, PROTOTYPE);
    assert_eq!(refusal(&mut app, START, &["template=x"]), no_template);
    assert_eq!(
        refusal(&mut app, START, &["template=blank"]),
        "the project already has a design checklist"
    );
    assert_eq!(
        refusal(&mut app, RUN, &["item=99"]),
        "the design checklist has no item `99`"
    );
}

/// What the template is, is refused before the hold on the project file; the
/// edit itself comes after it. A run and a read edit nothing, so a hold does
/// not bar them.
#[test]
fn a_held_project_file_bars_the_edits_only() {
    let (mut source, _, _source_dir) = app();
    answer(&mut source, START, PROTOTYPE);
    let stored = source.document_state.projects[0]
        .data
        .design_checklist_value()
        .cloned();

    let (host, book) = holder_host();
    let dir = tempfile::tempdir().expect("a folder");
    let app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
    let mut app = app.with_extensions(host);
    let project = &app.document_state.projects[0];
    write_project(&project.path, &project.data).expect("the project file");
    hold(&book, &project.path);

    let why = refusal(&mut app, START, &["template=x"]);
    assert!(why.contains("`x`"), "{why}");
    let why = refusal(&mut app, RESET, &[]);
    assert!(why.contains("no design checklist"), "{why}");
    let why = refusal(&mut app, START, PROTOTYPE);
    assert!(why.contains(HELD_REASON), "{why}");
    assert!(items(&app).is_empty());

    // A checklist the file brought.
    let data = &mut app.document_state.projects[0].data;
    data.restore_design_checklist_value(stored);
    let before = items(&app);
    for (command, operands) in [(START, PROTOTYPE), (RESET, &[][..])] {
        let why = refusal(&mut app, command, operands);
        assert!(why.contains(HELD_REASON), "{command}: {why}");
    }
    assert!(matches!(run(&mut app, RUN, &[]), CommandOutcome::Ran));
    assert!(answer(&mut app, READ, &[])["last_run"].is_string());
    assert_eq!(items(&app), before);
}

/// A start or a reset from a saved template waits for the library. What is
/// refused after that read is the tab's line too; a refusal given at once is
/// not.
#[test]
fn only_a_refusal_after_the_library_read_is_the_tabs_line() {
    let (mut app, id, _dir) = app();
    let unknown = Some(ChecklistProblem::UnknownSavedTemplate("Nobody 2326".into()));

    refusal(&mut app, RESET, &[]);
    refusal(&mut app, START, &["template=x"]);
    assert_eq!(tab(&app, id).problem, None);
    let (outcome, read) = begin(&mut app, START, &["template=user:Nobody 2326"]);
    assert!(
        matches!(outcome, CommandOutcome::Deferred { .. }),
        "{outcome:?}"
    );
    settle(&mut app, read);
    assert_eq!(tab(&app, id).problem, unknown);

    // Started from a template the library has lost: the reset reads it too.
    answer(&mut app, START, &["template=blank"]);
    let data = &mut app.document_state.projects[0].data;
    let mut stored = data
        .design_checklist_value()
        .cloned()
        .expect("a started checklist");
    stored["template"] = json!("user:Nobody 2326");
    data.restore_design_checklist_value(Some(stored));
    let added = send(&mut app, id, ChecklistMsg::AddPressed);
    settle(&mut app, added);
    assert_eq!(tab(&app, id).problem, None);
    let why = refusal(&mut app, RESET, &[]);
    assert_eq!(why, "no saved checklist template is called `Nobody 2326`");
    assert_eq!(tab(&app, id).problem, unknown);
}

/// The tab and the commands share the one run: while it goes on the tab says
/// so, and a second one is not started and is no refusal.
#[test]
fn a_run_under_way_keeps_a_second_one_out() {
    let (mut app, id, _dir) = app();
    start(&mut app, id, ChecklistTemplate::PrototypeBuild);
    let (outcome, drc_only) = begin(&mut app, RUN, &["item=3"]);
    assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
    assert!(shows(&app, id, "Checking…"));
    assert_eq!(answer(&mut app, READ, &[])["last_run"], Value::Null);

    let (outcome, all) = begin(&mut app, RUN, &[]);
    assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
    let pressed = send(&mut app, id, ChecklistMsg::RunPressed);
    for task in [all, pressed, drc_only] {
        settle(&mut app, task);
    }
    assert!(!shows(&app, id, "Checking…"));
    let read = results(&mut app);
    assert_eq!(read[0], "not_run", "item 1's ERC was not checked");
    assert_eq!(read[2], "fails", "the project lists no board");

    assert!(matches!(run(&mut app, RUN, &[]), CommandOutcome::Ran));
    assert_ne!(results(&mut app)[0], "not_run", "the next run may start");
    assert!(undo(&mut app, id, true), "the start");
    assert!(!undo(&mut app, id, true), "a run is no undo step");
}

/// A run that did not finish is the last run: it has a time and no results,
/// also when it was of one item, and the tab says why.
#[test]
fn a_run_that_did_not_finish_replaces_the_results() {
    for only in [None, Some(vec!["checklist::erc".to_string()])] {
        let (mut app, id, _dir) = app();
        start(&mut app, id, ChecklistTemplate::PrototypeBuild);
        run(&mut app, RUN, &[]);
        assert_eq!(results(&mut app)[2], "fails");

        let failed = ChecklistRun {
            report: Err("the worker stopped".into()),
            finished_at: chrono::Utc::now(),
        };
        let msg = ChecklistMsg::RunFinished {
            run: Arc::new(failed),
            only,
        };
        let landed = send(&mut app, id, msg);
        settle(&mut app, landed);
        assert_eq!(results(&mut app)[2], "not_run");
        assert!(answer(&mut app, READ, &[])["last_run"].is_string());
        assert!(shows(
            &app,
            id,
            "The checks did not finish: the worker stopped"
        ));
    }
}

#[test]
fn a_closed_project_takes_its_results_with_it() {
    let (mut app, id, _dir) = app();
    run(&mut app, RUN, &[]);
    assert!(app.document_state.checklist_runs.last(id).is_some());

    close_project(&mut app, id);
    assert!(app.document_state.project_by_id(id).is_none());
    assert!(app.document_state.checklist_runs.last(id).is_none());
}

#[test]
fn a_run_that_ends_after_its_project_closed_leaves_nothing() {
    let (mut app, id, _dir) = app();
    start(&mut app, id, ChecklistTemplate::PrototypeBuild);
    let (outcome, under_way) = begin(&mut app, RUN, &[]);
    assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
    assert!(app.document_state.checklist_runs.is_running(id));

    // The started checklist is unsaved, so the close asks first.
    close_project(&mut app, id);
    assert!(app.ui_state.project_close_confirm.is_some());
    let discard = ProjectMsg::CloseConfirm(ProjectCloseChoice::DiscardAll);
    let closing = app.update(Message::Project(discard));
    settle(&mut app, closing);
    assert!(app.document_state.project_by_id(id).is_none());
    settle(&mut app, under_way);
    assert!(app.document_state.checklist_runs.last(id).is_none());
    assert!(!app.document_state.checklist_runs.is_running(id));

    // The tab drops the late message; the core refuses it by itself too.
    let late = ChecklistRun {
        report: Err("the project closed".into()),
        finished_at: chrono::Utc::now(),
    };
    (app.document_state).finish_checklist_run(id, Arc::new(late), None);
    assert!(app.document_state.checklist_runs.last(id).is_none());
}

#[test]
fn a_checklist_not_started_or_not_readable_answers_so() {
    let (mut app, _id, _dir) = app_as_jberg();
    let project = app.document_state.projects[0].path.display().to_string();
    assert_eq!(
        answer(&mut app, READ, &["owner=m.demir"]),
        json!({"project": project, "last_run": null, "user": "m.demir", "started": false})
    );

    let data = &mut app.document_state.projects[0].data;
    data.restore_design_checklist_value(Some(json!("from a newer build")));
    assert_eq!(
        answer(&mut app, READ, &[]),
        json!({"project": project, "last_run": null, "user": "j.berg", "unreadable": true})
    );
    for (command, operands) in [(START, PROTOTYPE), (RESET, &[][..])] {
        let why = refusal(&mut app, command, operands);
        assert!(why.contains("cannot be read"), "{command}: {why}");
    }
}

/// A sheet that names the project is not edited: what a person types on it
/// before and after a call from the window stays one undo step.
#[test]
fn a_call_leaves_the_typing_run_on_the_sheet_that_names_the_project() {
    let (mut app, _id, dir) = app();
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

    let file = dir.path().join("list.csv");
    let csv = format!("path={}", file.display());
    let export = [csv.as_str()];

    let begun = typed(&mut app, "R");
    let calls = [
        (START, PROTOTYPE),
        (RESET, &[][..]),
        (RUN, &[][..]),
        (READ, &[][..]),
        (EXPORT, &export[..]),
    ];
    for (number, (command, operands)) in calls.into_iter().enumerate() {
        let id = AppCommandId::new(command).expect("a catalog id");
        let mut all = vec![document.as_str()];
        all.extend_from_slice(operands);
        let args = CommandArgs::parse_operands(&id, &all).expect("the operands parse");
        let (outcome, task) = match app.run_query(&id, &args) {
            Some(ran) => ran,
            None => app.run_operands(&id, &args),
        };
        settle(&mut app, task);
        let taken = match outcome {
            CommandOutcome::Answered(_) | CommandOutcome::Ran => true,
            CommandOutcome::Deferred { .. } => command == EXPORT && file.is_file(),
            _ => false,
        };
        assert!(taken, "{command}: {outcome:?}");
        assert_eq!(
            typed(&mut app, &format!("R{number}")),
            begun,
            "{command}: one undo step"
        );
    }
}

/// The export judges the project, then the file it is to write, then the
/// checklist. It edits nothing, so it leaves the project clean.
#[test]
fn a_refused_export_names_the_first_thing_that_is_wrong() {
    let (mut app, _id, dir) = app();
    let operand = |name: &str| format!("path={}", dir.path().join(name).display());
    let (sheet, csv) = (operand("a.snxsch"), operand("list.csv"));

    assert_eq!(
        refused_without(&mut app, EXPORT, &[&sheet], &["document", "path"]),
        "no project for the design checklist: needs the operand `document`: \
         the project or one of its documents"
    );
    assert_eq!(
        refused_without(&mut app, EXPORT, &[&sheet], &["path"]),
        "needs the operand `path`: the CSV file"
    );
    let why = refusal(&mut app, EXPORT, &[&sheet]);
    assert!(why.contains("names a Signex document"), "{why}");
    assert_eq!(
        refusal(&mut app, EXPORT, &[&csv]),
        "the project has no design checklist yet"
    );
    assert!(!dir.path().join("list.csv").exists());
    assert!(!dirty(&app));
}

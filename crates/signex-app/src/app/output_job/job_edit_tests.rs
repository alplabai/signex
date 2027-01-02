//! What an edit of an Export Job says and leaves alone (#2326), for a
//! command and for the tab: the answer of a held and of a closed job, the
//! order of the refusals, the one Messages line of a refused edit, the bytes
//! a closed job is edited on, and where the tab differs from the command.

use std::path::{Path, PathBuf};

use iced::Task;
use serde_json::{Value, json};
use signex_engine::Command;
use signex_types::output_job::{JobOutput, JobProfile, OutputJob, OutputKind, RunTrigger};

use super::file::{read_output_job, write_output_job};
use super::pipeline_tests::{profile_job, start, validated, write_job};
use super::tab::{JobTabMsg, NamingMode};
use super::tests::{headless, project_app, refusal};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::settle;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use crate::test_scope::OwnLines;

fn answered(outcome: CommandOutcome) -> Value {
    match outcome {
        CommandOutcome::Answered(value) => value,
        other => panic!("not answered: {other:?}"),
    }
}

fn run(app: &mut Signex, id: &str, job: &Path, operands: &[&str]) -> CommandOutcome {
    let path = format!("path={}", job.display());
    let mut all = vec![path.as_str()];
    all.extend_from_slice(operands);
    headless(app, id, &all)
}

/// Ask for `id` on `job` as the window's person, its work not started.
fn ask(
    app: &mut Signex,
    id: &str,
    job: &Path,
    operands: &[&str],
) -> (CommandOutcome, Task<Message>) {
    let id = AppCommandId::new(id).expect("a catalog id");
    let path = format!("path={}", job.display());
    let mut all = vec![path.as_str()];
    all.extend_from_slice(operands);
    let args = CommandArgs::parse_operands(&id, &all).expect("the operands parse");
    app.run_operands(&id, &args)
}

fn send(app: &mut Signex, msg: JobTabMsg) {
    let task = app.update(Message::from(msg));
    settle(app, task);
}

fn open(app: &mut Signex, job: &Path) {
    let task = app.open_output_job_tab(job.to_path_buf());
    settle(app, task);
}

fn draft<'a>(app: &'a Signex, job: &Path) -> &'a OutputJob {
    app.document_state.output_jobs.get(job).expect("the draft")
}

fn dpi_typed(job: &Path, text: &str) -> JobTabMsg {
    JobTabMsg::OutputDpiEdited {
        job: job.to_path_buf(),
        name: "PDF".into(),
        text: text.into(),
    }
}

fn gerber_added(job: &Path) -> JobTabMsg {
    JobTabMsg::OutputAdded {
        job: job.to_path_buf(),
        kind: OutputKind::Gerber,
    }
}

#[test]
fn a_held_job_answers_its_fault_and_a_closed_one_does_not() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut app = project_app(dir.path());
    let job = write_job(dir.path(), &profile_job());
    let result = json!({"output": "Gerber", "kind": "gerber"});

    let closed = answered(run(&mut app, "add_job_output", &job, &["kind=gerber"]));
    assert_eq!(
        closed,
        json!({"job": job.display().to_string(), "saved": true, "result": result})
    );

    write_output_job(&job, &profile_job()).expect("the job file");
    open(&mut app, &job);
    let held = answered(run(&mut app, "add_job_output", &job, &["kind=gerber"]));
    assert_eq!(
        held,
        json!({
            "job": job.display().to_string(),
            "saved": false,
            "fault": null,
            "result": result,
        })
    );
}

/// A resolution out of range is kept while a person types it and the job's
/// fault says so; a command that gives one is refused.
#[test]
fn the_tab_keeps_a_resolution_out_of_range_and_a_command_refuses_it() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut app = project_app(dir.path());
    let job = write_job(dir.path(), &profile_job());
    open(&mut app, &job);

    send(&mut app, dpi_typed(&job, "5000"));
    let typed = draft(&app, &job).clone();
    assert_eq!(typed.output("PDF").and_then(|o| o.dpi), Some(5000));
    assert!(app.document_state.is_document_dirty(&job));

    let refused = run(&mut app, "set_job_output", &job, &["name=PDF", "dpi=5000"]);
    assert!(refusal(&refused).contains("`dpi` is"), "{refused:?}");
    assert_eq!(draft(&app, &job), &typed);

    let other = answered(run(
        &mut app,
        "set_job_output",
        &job,
        &["name=BOM", "enabled=false"],
    ));
    assert_eq!(
        other["fault"], "output \"PDF\": 5000 dpi is outside 36 to 1200",
        "{other}"
    );
    assert!(
        !draft(&app, &job).outputs[1].enabled,
        "it is made all the same"
    );
}

/// The operands come first, then the job they name: its kind, its folder,
/// its file.
#[test]
fn the_refusals_come_in_one_order() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let elsewhere = tempfile::tempdir().expect("a temp folder");
    let mut app = project_app(dir.path());
    let stray_sheet = elsewhere.path().join("main.snxsch");
    let stray_job = elsewhere.path().join("fab.snxout");
    let no_file = dir.path().join("none.snxout");
    for (job, kind, why) in [
        (&stray_sheet, "kind=photo", "`kind` is one of"),
        (
            &stray_sheet,
            "kind=bom",
            "is not an Export Job (.snxout) file",
        ),
        (&stray_job, "kind=photo", "`kind` is one of"),
        (
            &stray_job,
            "kind=bom",
            "is not in the folder of an open project",
        ),
        (&no_file, "kind=photo", "`kind` is one of"),
        (&no_file, "kind=bom", "is not there"),
    ] {
        let said = refusal(&run(&mut app, "add_job_output", job, &[kind]));
        assert!(said.contains(why), "{} {kind}: {said}", job.display());
    }
    assert!(!no_file.exists() && !stray_job.exists());
}

/// A command's edit the draft refuses is a line in Messages as well as the
/// answer; one on a closed job is the answer alone.
#[test]
fn a_refused_edit_of_a_held_job_is_one_messages_line() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut app = project_app(dir.path());
    let job = write_job(dir.path(), &profile_job());
    let caught = OwnLines::begin();
    let operands = ["name=Nope", "enabled=false"];
    let line = format!(
        "Export Job {}: the job has no output named \"Nope\"",
        job.display()
    );

    let closed = run(&mut app, "set_job_output", &job, &operands);
    assert!(refusal(&closed).contains("no output named"), "{closed:?}");
    assert_eq!(caught.count(&line), 0, "{:?}", caught.messages());

    open(&mut app, &job);
    let held = run(&mut app, "set_job_output", &job, &operands);
    assert!(refusal(&held).contains("no output named"), "{held:?}");
    assert_eq!(caught.count(&line), 1, "{:?}", caught.messages());
}

#[test]
fn an_edit_that_changes_nothing_leaves_the_job_saved() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut app = project_app(dir.path());
    let job = write_job(dir.path(), &profile_job());
    open(&mut app, &job);

    let answer = answered(run(
        &mut app,
        "set_job_output",
        &job,
        &["name=PDF", "enabled=true"],
    ));

    assert_eq!(answer["saved"], false);
    assert_eq!(answer["result"]["name"], "PDF");
    assert!(!app.document_state.is_document_dirty(&job));
}

/// A closed job is edited on what its file holds when the write runs: two
/// edits asked for before either ran, and a change made outside after them,
/// are all kept.
#[test]
fn a_closed_job_is_edited_on_the_bytes_the_write_finds() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut app = project_app(dir.path());
    let job = write_job(dir.path(), &profile_job());
    let (first, gerber) = ask(&mut app, "add_job_output", &job, &["kind=gerber"]);
    let (second, drill) = ask(&mut app, "add_job_output", &job, &["kind=nc_drill"]);
    let mut outside = profile_job();
    outside
        .outputs
        .push(JobOutput::new("Theirs", OutputKind::Bom));
    write_output_job(&job, &outside).expect("the job file");

    settle(&mut app, Task::batch([gerber, drill]));

    let saved = read_output_job(&job).expect("the job file");
    for name in ["Theirs", "Gerber", "NC Drill"] {
        assert!(saved.output(name).is_some(), "{name}: {saved:?}");
    }
    for (outcome, name) in [(first, "Gerber"), (second, "NC Drill")] {
        let CommandOutcome::Deferred { ticket } = outcome else {
            panic!("not waiting: {outcome:?}");
        };
        let ended = app.take_finished_edit(ticket).expect("it ended");
        assert_eq!(answered(ended)["result"]["output"], name);
    }
    assert!(!app.document_state.output_jobs.contains_key(&job));
}

/// A job's edit is none of the sheet in view: what a person types on that
/// sheet before and after it stays one undo step.
#[test]
fn a_job_edit_leaves_the_typing_run_on_the_sheet_in_view() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut app = project_app(dir.path());
    let job = write_job(dir.path(), &profile_job());
    let sheet = (app.document_state.edit_path())
        .expect("a sheet in view")
        .to_path_buf();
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

    let begun = typed(&mut app, "R");
    let (outcome, write) = ask(&mut app, "add_job_output", &job, &["kind=gerber"]);
    assert!(
        matches!(outcome, CommandOutcome::Deferred { .. }),
        "{outcome:?}"
    );

    assert_eq!(typed(&mut app, "RC"), begun, "one undo step");
    settle(&mut app, write);
}

/// An open job edited while it runs, once on the tab and once by a command:
/// the end of the run adds its history line and keeps both edits unsaved.
#[test]
fn edits_made_during_a_run_stay_when_it_ends() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut app = project_app(dir.path());
    let mut content = profile_job();
    content.profiles[0].validate = true;
    let job = write_job(dir.path(), &content);
    open(&mut app, &job);
    let started = start(&mut app, &job, content.clone(), RunTrigger::Manual);

    send(
        &mut app,
        JobTabMsg::OutputEnabledToggled {
            job: job.clone(),
            name: "PDF".into(),
        },
    );
    answered(run(&mut app, "add_job_output", &job, &["kind=gerber"]));
    assert!(app.output_jobs().runs.running(&job).is_some(), "it runs");
    assert!(draft(&app, &job).history.is_empty(), "no line before");
    let end = validated(&mut app, started, 1);
    settle(&mut app, end);

    assert!(app.output_jobs().runs.running(&job).is_none(), "it ended");
    let held = draft(&app, &job);
    assert!(!held.outputs[0].enabled, "the tab's edit");
    let names: Vec<&str> = held.outputs.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(names, ["PDF", "BOM", "Netlist", "Gerber"]);
    assert_eq!(held.history.len(), 1, "the run's line");
    assert!(app.document_state.is_document_dirty(&job));
    assert_eq!(read_output_job(&job).expect("the file"), content);
}

/// Add Output on the tab: a free name, ticked in the profile on show, which
/// is not the default here, and picked.
#[test]
fn the_tab_ticks_a_new_output_in_the_profile_on_show_and_picks_it() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut app = project_app(dir.path());
    let mut content = profile_job();
    content.profiles.push(JobProfile::new("Docs", Vec::new()));
    let job = write_job(dir.path(), &content);
    open(&mut app, &job);
    send(
        &mut app,
        JobTabMsg::ProfilePicked {
            job: job.clone(),
            name: "Docs".into(),
        },
    );

    send(&mut app, gerber_added(&job));
    send(&mut app, gerber_added(&job));

    let held = draft(&app, &job);
    let ticked = |name: &str| held.profile(name).expect("the profile").outputs.clone();
    assert_eq!(ticked("Docs"), ["Gerber", "Gerber 2"]);
    assert_eq!(ticked("Release"), ["PDF", "BOM"]);
    let picked = app.output_jobs().tabs[&job].selected.as_deref();
    assert_eq!(picked, Some("Gerber 2"));
}

/// A tab edit the job does not take is undone and named once in Messages;
/// a profile name being typed stays open.
#[test]
fn a_refused_tab_edit_is_undone_and_named_once() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut app = project_app(dir.path());
    let job = write_job(dir.path(), &profile_job());
    open(&mut app, &job);
    let confirmed = || JobTabMsg::ProfileNamingConfirmed { job: job.clone() };
    let caught = OwnLines::begin();

    send(&mut app, dpi_typed(&job, "abc"));
    assert_eq!(caught.count("dpi is a whole number from 36 to 1200"), 1);

    send(&mut app, confirmed());
    assert_eq!(caught.count("no profile name is being typed"), 1);

    send(
        &mut app,
        JobTabMsg::ProfileNamingStarted {
            job: job.clone(),
            mode: NamingMode::Rename,
        },
    );
    send(
        &mut app,
        JobTabMsg::ProfileNameEdited {
            job: job.clone(),
            text: "  ".into(),
        },
    );
    send(&mut app, confirmed());
    assert_eq!(caught.count("a profile needs a name"), 1);
    let naming = app.output_jobs().tabs[&job].naming.clone();
    assert_eq!(naming, Some((NamingMode::Rename, "  ".to_string())));

    assert_eq!(draft(&app, &job), &profile_job());
    assert!(!app.document_state.is_document_dirty(&job));
}

/// A tab edit of a job whose file is not read yet changes nothing and says
/// nothing.
#[test]
fn a_tab_edit_of_a_job_not_held_does_nothing() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut app = project_app(dir.path());
    let job: PathBuf = write_job(dir.path(), &profile_job());
    let caught = OwnLines::begin();

    send(&mut app, gerber_added(&job));
    send(&mut app, dpi_typed(&job, "abc"));

    assert!(!app.document_state.output_jobs.contains_key(&job));
    assert!(!app.document_state.is_document_dirty(&job));
    assert!(!caught.said("Export Job"), "{:?}", caught.messages());
    assert_eq!(read_output_job(&job).expect("the file"), profile_job());
}

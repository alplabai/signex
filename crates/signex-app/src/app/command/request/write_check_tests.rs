//! The check after a run (ADR-0008 D10), by commands only these tests have:
//! what stays inside its class is silent, what goes beyond it is said once in
//! Messages and once in the journal, and nothing is refused or undone.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_commands::capability::Capability;
use signex_commands::catalog::{
    CommandFlags, CommandMetadata, InstalledCatalog, Operand, OperandKind,
};
use signex_commands::write_footprint::WriteFootprint;
use signex_types::schematic::{SchematicSheet, SelectedItem, SelectedKind};
use uuid::Uuid;

use super::write_check::RunWrites;
use super::{AgentGatePassed, CommandRequest, RequestOutcome, RequestSurface};
use crate::app::agent::journal::tests_support::{journals_on, sink_read};
use crate::app::agent::journal::{AdmissionEntry, BeyondClass, Journal, Report};
use crate::app::agent::tests::{app_at_work, end_the_wire};
use crate::app::command::operand_handlers::OperandHandler;
use crate::app::command::queries::tests::{WIRE_A, uid};
use crate::app::command::{CommandArgs, CommandOutcome, Ran};
use crate::app::state::command_registry::CommandRegistryBuilder;
use crate::app::{EditMsg, Message, Signex, add_sheet_with, app_workspace};
use crate::keymap::AppCommandId;
use crate::task_driver::TaskDriver;
use crate::test_scope::OwnLines;

const OPTIONAL_DOCUMENT: &[Operand] = &[Operand {
    name: "document",
    kind: OperandKind::Document,
    required: false,
}];

const fn row(id: &'static str, class: Option<WriteFootprint>) -> CommandMetadata {
    CommandMetadata {
        id,
        category: "sample",
        flags: CommandFlags::RUNS_HEADLESS,
        operands: OPTIONAL_DOCUMENT,
        capability: Some(Capability::Edit),
        write_footprint: class,
        ..CommandMetadata::DEFAULT
    }
}

/// Two rows over the same handlers: one says what it writes, one does not.
pub(super) static NAMED: CommandMetadata = row("probe_named", Some(WriteFootprint::NamedDocument));
pub(super) static UNDECLARED: CommandMetadata = row("probe_undeclared", None);

/// Words of the report that name no value.
const SAID: &str = "outside the class it declares";

fn change(app: &mut Signex, name: &str) {
    let path = (app.document_state.engines.keys())
        .find(|path| path.ends_with(name))
        .cloned()
        .expect("an open sheet");
    app.document_state.mark_document_dirty(&path);
}

pub(super) fn changes_nothing(_: &mut Signex, _: &CommandArgs) -> Ran {
    (CommandOutcome::Ran, Task::none())
}

/// Writes the file of a sheet and no open document, as an edit of a closed
/// job or notebook does.
pub(super) fn writes_a_closed_file(app: &mut Signex, _: &CommandArgs) -> Ran {
    let dir = PathBuf::from(&app.document_state.projects[0].data.dir);
    std::fs::write(dir.join("closed.snxout"), "changed").expect("written");
    (CommandOutcome::Ran, Task::none())
}

pub(super) fn changes_a(app: &mut Signex, _: &CommandArgs) -> Ran {
    change(app, "a.snxsch");
    (CommandOutcome::Ran, Task::none())
}

pub(super) fn changes_a_and_b(app: &mut Signex, _: &CommandArgs) -> Ran {
    change(app, "a.snxsch");
    change(app, "b.snxsch");
    (CommandOutcome::Ran, Task::none())
}

fn changes_a_and_a_loose_sheet(app: &mut Signex, _: &CommandArgs) -> Ran {
    change(app, "a.snxsch");
    change(app, "loose.snxsch");
    (CommandOutcome::Ran, Task::none())
}

pub(super) fn changes_a_and_leaves_a_task(app: &mut Signex, _: &CommandArgs) -> Ran {
    change(app, "a.snxsch");
    // Work, not `Task::done`: a message that is ready at once is not seen.
    let work = std::future::ready(());
    let later = Task::perform(work, |()| Message::Edit(EditMsg::Undo));
    (CommandOutcome::Ran, later)
}

fn changes_a_and_refuses(app: &mut Signex, _: &CommandArgs) -> Ran {
    change(app, "a.snxsch");
    (CommandOutcome::disabled("no"), Task::none())
}

/// A project in `dir` with the open sheets `a` and `b`, a sheet of no
/// project, and `row` run by `handler` as the app's only command.
pub(super) fn app_running(
    dir: &Path,
    row: &'static CommandMetadata,
    handler: OperandHandler,
) -> Signex {
    let mut app = app_with_a(dir, SchematicSheet::default());
    let catalog = InstalledCatalog::new([row]).expect("one row");
    app.commands = CommandRegistryBuilder::new(catalog)
        .handlers([(row.id, handler)])
        .build()
        .expect("one id");
    app
}

/// A project in `dir` with the open sheets `a`, holding what `a` holds, and
/// `b`, and a sheet of no project, which is the one in view. The app runs its
/// own commands.
pub(super) fn app_with_a(dir: &Path, a: SchematicSheet) -> Signex {
    let mut app = app_workspace(&dir.to_string_lossy(), &["a.snxsch", "b.snxsch"]);
    for (name, id, holds) in [
        ("a.snxsch", 1, a),
        ("b.snxsch", 2, SchematicSheet::default()),
        ("elsewhere/loose.snxsch", 3, SchematicSheet::default()),
    ] {
        let sheet = SchematicSheet {
            uuid: Uuid::from_u128(id),
            paper_size: "A4".into(),
            ..holds
        };
        add_sheet_with(&mut app, &dir.join(name), sheet);
    }
    app.document_state.track_document_revisions();
    app
}

/// The request to run `row` on `document`.
pub(super) fn request_on(app: &Signex, row: &CommandMetadata, document: &Path) -> CommandRequest {
    let command = AppCommandId::new(row.id).expect("a valid id");
    let document = format!("document={}", document.display());
    let args = (app.parse_operands(&command, &[&document])).expect("operands parse");
    CommandRequest::new(command, args)
}

/// Run `request` as a command client does; what it came to.
pub(super) fn run(app: &mut Signex, request: CommandRequest) -> (RequestOutcome, RunWrites) {
    let agent = RequestSurface::Agent(AgentGatePassed::after_gate());
    let subject = app.agent_subject();
    let (outcome, _task, wrote) = app.run_admitted_request(agent, &subject, request);
    (outcome, wrote)
}

/// What `handler` run by `row` on the sheet `a` came to, and the lines it
/// said of a run beyond its class.
fn run_on_a(
    row: &'static CommandMetadata,
    handler: OperandHandler,
) -> (tempfile::TempDir, RunWrites, Vec<String>) {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = app_running(dir.path(), row, handler);
    let request = request_on(&app, row, &dir.path().join("a.snxsch"));
    let caught = OwnLines::begin();
    let (_, wrote) = run(&mut app, request);
    (dir, wrote, reports(&caught))
}

fn reports(caught: &OwnLines) -> Vec<String> {
    let mut lines = caught.messages();
    lines.retain(|line| line.contains(SAID));
    lines
}

/// The sheet `a`, which the command may change, and `b`, which it may not:
/// only the second is reported, and both keep the change.
#[test]
fn a_command_that_goes_beyond_its_class_is_reported_and_keeps_its_work() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = app_running(dir.path(), &NAMED, changes_a_and_b);
    let (a, b) = (dir.path().join("a.snxsch"), dir.path().join("b.snxsch"));
    let request = request_on(&app, &NAMED, &a);

    let caught = OwnLines::begin();
    let (outcome, wrote) = run(&mut app, request);

    assert_eq!(wrote, RunWrites::Outside(vec![b.clone()]));
    assert!(matches!(outcome, RequestOutcome::Ran { .. }), "{outcome:?}");
    for path in [&a, &b] {
        assert!(app.document_state.is_document_dirty(path), "{path:?}");
    }
    let lines = reports(&caught);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains(NAMED.id), "{lines:?}");
    assert!(lines[0].contains("(`named`): 1,"), "{lines:?}");
}

/// A request's reply carries the Messages lines its work wrote, so none of
/// them names a document the command changed.
#[test]
fn no_messages_line_of_the_run_names_a_document() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = app_running(dir.path(), &NAMED, changes_a_and_b);
    let request = request_on(&app, &NAMED, &dir.path().join("a.snxsch"));
    let caught = OwnLines::begin();
    run(&mut app, request);
    let lines = caught.messages();
    assert!(!lines.is_empty());
    assert!(
        lines.iter().all(|line| !line.contains("b.snxsch")),
        "{lines:?}"
    );
}

/// The report says what the check does not see.
#[test]
fn a_report_names_what_is_not_compared() {
    let (_dir, _, lines) = run_on_a(&NAMED, changes_a_and_b);
    for part in [
        "work that lands after the run",
        "files written straight to disk",
        "a closed job, notebook or diagram",
        "runs outside the request path",
    ] {
        assert!(lines[0].contains(part), "{part}: {lines:?}");
    }
}

#[test]
fn a_command_that_stays_inside_its_class_is_silent() {
    let (_dir, wrote, lines) = run_on_a(&NAMED, changes_a);
    assert_eq!(wrote, RunWrites::Inside);
    assert_eq!(lines, Vec::<String>::new());
}

/// Silence is not a pass: a run that changed nothing, wrote a closed file,
/// was refused, or left work behind is not told as one that stayed inside.
#[test]
fn a_run_that_shows_nothing_is_not_read_as_inside() {
    let cases: [(OperandHandler, RunWrites); 4] = [
        (changes_nothing, RunWrites::Nothing),
        (writes_a_closed_file, RunWrites::Nothing),
        (changes_a_and_refuses, RunWrites::Nothing),
        (changes_a_and_leaves_a_task, RunWrites::LandsLater),
    ];
    for (handler, expected) in cases {
        let (_dir, wrote, lines) = run_on_a(&NAMED, handler);
        assert_eq!(wrote, expected);
        assert_eq!(lines, Vec::<String>::new());
    }
}

/// A call that names no document is held to the sheet in view.
#[test]
fn a_call_without_a_document_is_held_to_the_one_in_view() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = app_running(dir.path(), &NAMED, changes_a);
    let loose = dir.path().join("elsewhere/loose.snxsch");
    assert_eq!(app.document_state.edit_path(), Some(loose.as_path()));

    let command = AppCommandId::new(NAMED.id).expect("a valid id");
    let (_, wrote) = run(&mut app, CommandRequest::new(command, CommandArgs::none()));

    assert_eq!(wrote, RunWrites::Outside(vec![dir.path().join("a.snxsch")]));
}

/// A row that declares no class is held to the project and is not verified:
/// what it changed beyond it is no warning for the person.
#[test]
fn an_undeclared_row_is_held_to_the_project_and_warns_nobody() {
    let (_dir, wrote, lines) = run_on_a(&UNDECLARED, changes_a_and_b);
    assert_eq!(wrote, RunWrites::Inside);
    assert_eq!(lines, Vec::<String>::new());

    let (dir, wrote, lines) = run_on_a(&UNDECLARED, changes_a_and_a_loose_sheet);
    let loose = dir.path().join("elsewhere/loose.snxsch");
    assert_eq!(wrote, RunWrites::Outside(vec![loose]));
    assert_eq!(lines, Vec::<String>::new());
}

/// The journal gets a line of its own after the decision's, which carries no
/// `beyond`.
#[test]
fn a_run_beyond_its_class_is_one_more_line_of_the_admission_journal() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = app_running(dir.path(), &NAMED, changes_a_and_b);
    journals_on(&mut app);
    let request = request_on(&app, &NAMED, &dir.path().join("a.snxsch"));

    run_to_the_journals(&mut app, request);

    let lines = admission_lines(dir.path());
    let beyond: Vec<_> = lines.iter().map(|line| line.beyond.clone()).collect();
    let said = BeyondClass {
        class: "named".to_string(),
        documents: 1,
    };
    assert_eq!(beyond, [None, Some(said)]);
    assert!(lines.iter().all(|line| line.command == NAMED.id));
    assert_eq!(lines[0].rule, lines[1].rule, "what let the command in");
    let decision = lines[0].clone().to_line();
    assert!(!decision.contains("beyond"), "{decision}");
}

/// Run `request` as a command client does, its journal lines written.
fn run_to_the_journals(app: &mut Signex, request: CommandRequest) {
    let agent = RequestSurface::Agent(AgentGatePassed::after_gate());
    let subject = app.agent_subject();
    let (_, task) = app.run_command_request(agent, subject, request);
    (TaskDriver::new().settle(app, task)).expect("the lines are written");
}

/// The admission journal of the project in `dir`; empty when it has none.
fn admission_lines(dir: &Path) -> Vec<AdmissionEntry> {
    let journal = (dir.join(".signex")).join(Journal::Admission.file_name());
    let report: Report<AdmissionEntry> = sink_read(&journal).expect("a readable journal");
    report.entries
}

/// Changes the sheet `a` of one project and `theirs` of another.
fn changes_a_and_another_projects_sheet(app: &mut Signex, _: &CommandArgs) -> Ran {
    change(app, "a.snxsch");
    change(app, "theirs.snxsch");
    (CommandOutcome::Ran, Task::none())
}

/// Two open projects: the journal of one never names the other's sheet,
/// whether the call names a document (its project alone gets the line) or
/// none (each project gets it).
#[test]
fn no_journal_names_another_projects_document() {
    for names_a_document in [true, false] {
        let ours = tempfile::tempdir().expect("temp dir");
        let other = tempfile::tempdir().expect("temp dir");
        let mut app = app_running(ours.path(), &NAMED, changes_a_and_another_projects_sheet);
        let mut project = app.document_state.projects[0].clone();
        project.id = app.document_state.mint_project_id();
        project.path = other.path().join("ProjectB.snxprj");
        project.data.name = "ProjectB".to_string();
        project.data.dir = other.path().display().to_string();
        project.data.sheets.truncate(1);
        project.data.sheets[0].filename = "theirs.snxsch".to_string();
        project.data.schematic_root = Some("theirs.snxsch".to_string());
        app.document_state.projects.push(project);
        let sheet = SchematicSheet {
            uuid: Uuid::from_u128(4),
            paper_size: "A4".into(),
            ..Default::default()
        };
        add_sheet_with(&mut app, &other.path().join("theirs.snxsch"), sheet);
        app.document_state.track_document_revisions();
        journals_on(&mut app);

        let mut request = request_on(&app, &NAMED, &ours.path().join("a.snxsch"));
        if !names_a_document {
            request.args = CommandArgs::none();
        }
        run_to_the_journals(&mut app, request);

        let reached = if names_a_document {
            vec![ours.path()]
        } else {
            vec![ours.path(), other.path()]
        };
        for dir in reached {
            let lines = admission_lines(dir);
            let beyond = lines.iter().filter(|line| line.beyond.is_some()).count();
            assert_eq!(beyond, 1, "{lines:?}");
            for line in lines.into_iter().map(AdmissionEntry::to_line) {
                assert!(!line.contains(".snxsch"), "{line}");
            }
        }
        if names_a_document {
            assert!(admission_lines(other.path()).is_empty());
        }
    }
}

/// A built-in edit of the person's, whose row declares the named document:
/// seen to stay inside it, and nothing said.
#[test]
fn a_built_in_edit_in_the_window_says_nothing_new() {
    let mut app = app_at_work();
    app.interaction_state.current_tool = crate::app::Tool::Select;
    end_the_wire(&mut app);
    app.interaction_state.active_canvas_mut().selected =
        vec![SelectedItem::new(uid(WIRE_A), SelectedKind::Wire)];
    app.document_state.track_document_revisions();

    let caught = OwnLines::begin();
    let command = AppCommandId::new("delete_selection").expect("a valid id");
    let request = CommandRequest::new(command, CommandArgs::none());
    let window = RequestSurface::Gui { window: None };
    let person = app.window_subject();
    let (_, _task, wrote) = app.run_admitted_request(window, &person, request);

    assert!(
        matches!(wrote, RunWrites::Inside | RunWrites::LandsLater),
        "{wrote:?}"
    );
    assert_eq!(reports(&caught), Vec::<String>::new());
}

//! ADR-0008 D7, "Consent" (SS-0b part 3, #3720; exit check 5): an Ask opens a
//! consent ticket bound to a hash of the request and the revision of every
//! document of its project; only the window's `Person`-stamped answer
//! records an answer; the request uses it once, and only while the hash
//! still matches.

use iced::futures::channel::oneshot;
use serde_json::{Value, json};
use signex_commands::admission::RuleId;

use super::{AgentCall, AgentMsg, AgentReply, Input, app_at_work, app_in, line, path};
use crate::app::agent::{ApprovalAnswer, Origin};
use crate::app::command::{CommandArgs, CommandOutcome, CommandRequest};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use crate::task_driver::TaskDriver;

const PID: u32 = 4242;

fn color(file: &str, color: &str) -> Value {
    json!({"document": path(file).display().to_string(), "at": [5, 0], "color": color})
}

fn net_colors(app: &Signex, file: &str) -> usize {
    app.document_state.engines[&path(file)]
        .document()
        .net_colors
        .len()
}

/// The app at work in Manual mode, so an edit waits for the person.
fn manual() -> Signex {
    let mut app = app_at_work();
    app.agent.permission.project_modes.clear();
    app
}

/// Send `color_net` on `file` from process 4242; the reply waits here.
fn ask_color(app: &mut Signex, file: &str) -> oneshot::Receiver<String> {
    let token = app.agent.token().expect("a token").as_str().to_string();
    let text = json!({"token": token, "id": "color_net", "args": color(file, "#336699")});
    let (reply, answer) = AgentReply::channel();
    let call = AgentCall {
        pid: Some(PID),
        input: Input::Line(text.to_string()),
        reply,
    };
    let _task = app.update(Message::Agent(AgentMsg::Request(call)));
    answer
}

fn the_ticket(app: &Signex) -> u64 {
    *app.agent
        .permission
        .pending
        .keys()
        .next()
        .expect("a request waits")
}

fn read(answer: &mut oneshot::Receiver<String>) -> Value {
    let line = answer.try_recv().expect("sent").expect("answered");
    serde_json::from_str(&line).expect("a reply is JSON")
}

fn refused_by(reply: &Value, rule: RuleId) {
    assert_eq!(reply["status"], "refused", "{reply}");
    let reason = reply["reason"].as_str().unwrap_or_default();
    assert!(reason.contains(rule.name()), "{reason}");
}

/// The project's file, the footprint the fixture's requests hash.
fn project(app: &Signex) -> std::path::PathBuf {
    app.document_state.projects[0].path.clone()
}

/// `color_net` on `b.snxsch` as the agent sent it, with `color` instead.
fn color_request(color: &str) -> CommandRequest {
    let command = AppCommandId::new("color_net").expect("an id");
    let document = format!("document={}", path("b.snxsch").display());
    let color = format!("color={color}");
    let operands = ["at=5,0", color.as_str(), document.as_str()];
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands");
    CommandRequest::new(command, args)
}

/// D7: a whole-project command's ticket goes stale when any document of its
/// project changes while it waits; the person's Allow then runs nothing.
#[test]
fn a_ticket_goes_stale_when_any_document_of_the_project_changes() {
    let mut app = manual();
    let mut answer = ask_color(&mut app, "b.snxsch");
    let ticket = the_ticket(&app);
    // The person edits the other sheet of the project meanwhile.
    let junction = signex_types::schematic::Junction {
        uuid: uuid::Uuid::now_v7(),
        position: signex_types::schematic::Point::new(1.0, 1.0),
        ..Default::default()
    };
    app.document_state
        .engines
        .get_mut(&path("a.snxsch"))
        .expect("a is open")
        .execute(signex_engine::Command::PlaceJunction { junction })
        .expect("an edit meanwhile");
    let _task = app.update(Message::Agent(AgentMsg::ApprovalAnswered {
        ticket,
        answer: ApprovalAnswer::Allow,
    }));
    refused_by(&read(&mut answer), RuleId::ConsentStale);
    assert_eq!(net_colors(&app, "b.snxsch"), 0, "nothing ran");
}

/// D7: an answered ticket used once cannot be used again.
#[test]
fn a_replayed_ticket_is_refused() {
    let mut app = manual();
    let mut answer = ask_color(&mut app, "b.snxsch");
    let ticket = the_ticket(&app);
    let request = app.agent.permission.pending[&ticket].request.clone();
    let _task = app.update(Message::Agent(AgentMsg::ApprovalAnswered {
        ticket,
        answer: ApprovalAnswer::Allow,
    }));
    assert_eq!(read(&mut answer)["status"], "ran");
    let painted = net_colors(&app, "b.snxsch");

    let project = Some(project(&app));
    let _task = app.run_after_approval(ticket, request, project, Origin::agent(Some(PID)));
    let replayed = app
        .take_finished_edit(ticket)
        .expect("the replay is answered");
    let reason = format!("{replayed:?}");
    assert!(reason.contains(RuleId::ConsentUsed.name()), "{reason}");
    assert_eq!(net_colors(&app, "b.snxsch"), painted, "nothing ran again");
}

/// D7: a ticket answered for one request does not let an edited one run.
#[test]
fn an_edited_request_on_an_answered_ticket_is_refused() {
    let mut app = manual();
    let mut answer = ask_color(&mut app, "b.snxsch");
    let ticket = the_ticket(&app);
    let person = app.window_subject();
    let answered = app.document_state.record_answer(ticket, &person, true);
    assert_eq!(answered, Ok(()));

    let project = Some(project(&app));
    let edited = color_request("#000000");
    let _task = app.run_after_approval(ticket, edited, project, Origin::agent(Some(PID)));
    refused_by(&read(&mut answer), RuleId::ConsentStale);
    assert_eq!(net_colors(&app, "b.snxsch"), 0, "nothing ran");
}

/// D7: an answer is recorded only from a `Person`-stamped `answer` call.
#[test]
fn an_agent_cannot_answer_its_own_ask() {
    let mut app = manual();
    let _answer = ask_color(&mut app, "b.snxsch");
    let ticket = the_ticket(&app);
    let agent = app.agent_subject();
    let answered = app.document_state.record_answer(ticket, &agent, true);
    assert_eq!(answered, Err(RuleId::PersonOnly));
    assert_eq!(app.agent.permission.pending.len(), 1, "it still waits");
}

fn allow(app: &mut Signex, ticket: u64) {
    let _task = app.update(Message::Agent(AgentMsg::ApprovalAnswered {
        ticket,
        answer: ApprovalAnswer::Allow,
    }));
}

/// Send `line` from process 4242; the reply waits here.
fn ask_line(app: &mut Signex, text: String) -> oneshot::Receiver<String> {
    let (reply, answer) = AgentReply::channel();
    let call = AgentCall {
        pid: Some(PID),
        input: Input::Line(text),
        reply,
    };
    let _task = app.update(Message::Agent(AgentMsg::Request(call)));
    answer
}

/// `color_net` on the sheet `sheet`, sent from process 4242.
fn ask_color_on(app: &mut Signex, sheet: &std::path::Path) -> oneshot::Receiver<String> {
    let args = json!({"document": sheet.display().to_string(), "at": [5, 0], "color": "#336699"});
    let text = line(app, "color_net", args);
    ask_line(app, text)
}

fn colors_on(app: &Signex, sheet: &std::path::Path) -> usize {
    app.document_state.engines[sheet]
        .document()
        .net_colors
        .len()
}

/// The fixture's project in `dir` in Manual mode, with its Design Notebook
/// read and open in its tab.
fn manual_with_notebook(dir: &std::path::Path) -> Signex {
    let notebook = signex_notebook::notebook_path(dir);
    std::fs::create_dir_all(notebook.parent().expect("a folder")).expect("the folder");
    std::fs::write(&notebook, "+++\nformat = \"snxnbk/1\"\n+++\n= Notes\n").expect("written");
    let mut app = app_in(dir);
    app.agent.permission.project_modes.clear();
    let project = Some(app.document_state.projects[0].id);
    let open = crate::app::notebook_tab::NotebookMsg::OpenRequested { project };
    TaskDriver::new()
        .send(&mut app, Message::from(open))
        .expect("read");
    app
}

fn type_in_notebook(app: &mut Signex) {
    use iced::widget::text_editor::{Action, Edit};
    let project_id = app.document_state.projects[0].id;
    let typed = crate::app::notebook_tab::NotebookMsg::TextActed {
        project_id,
        action: Action::Edit(Edit::Insert('x')),
    };
    TaskDriver::new()
        .send(app, Message::from(typed))
        .expect("typed");
}

/// D10 in SS-0b: the project's Design Notebook is one of its documents, so
/// typing in it while the request waits makes the ticket stale, with the
/// notebook already unsaved when the request was asked.
#[test]
fn a_ticket_goes_stale_when_the_projects_notebook_changes() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = manual_with_notebook(dir.path());
    type_in_notebook(&mut app);
    let sheet = dir.path().join("b.snxsch");
    let mut answer = ask_color_on(&mut app, &sheet);
    let ticket = the_ticket(&app);
    type_in_notebook(&mut app);

    allow(&mut app, ticket);

    refused_by(&read(&mut answer), RuleId::ConsentStale);
    assert_eq!(colors_on(&app, &sheet), 0, "nothing ran");
}

/// D7, D10: closing a clean document of the project changes no document, so
/// the ticket still holds.
#[test]
fn a_request_runs_when_a_clean_document_of_the_project_closes_meanwhile() {
    let mut app = manual();
    let mut answer = ask_color(&mut app, "b.snxsch");
    let ticket = the_ticket(&app);
    let a = path("a.snxsch");
    let tab = (app.document_state.tabs.iter()).position(|tab| tab.path == a);
    let _closed = app.close_tab_parking_dirty(tab.expect("a's tab"));

    allow(&mut app, ticket);

    assert_eq!(read(&mut answer)["status"], "ran");
}

/// D7, D10: opening a document of the project changes no document, so the
/// ticket still holds.
#[test]
fn a_request_runs_when_a_document_of_the_project_opens_meanwhile() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = app_in(dir.path());
    app.agent.permission.project_modes.clear();
    let c = dir.path().join("c.snxsch");
    (app.document_state.projects[0].data.sheets).push(super::sheet_entry("c"));
    let sheet = dir.path().join("b.snxsch");
    let before = colors_on(&app, &sheet);
    let mut answer = ask_color_on(&mut app, &sheet);
    let ticket = the_ticket(&app);
    let loaded = crate::app::command::queries::tests::sheet(102);
    app.open_schematic_tab(c.clone(), "c".to_string(), loaded);
    assert!(app.document_state.engines.contains_key(&c), "opened");

    allow(&mut app, ticket);

    assert_eq!(read(&mut answer)["status"], "ran");
    assert!(colors_on(&app, &sheet) > before, "it ran");
}

fn add_task(app: &mut Signex, text: &str) {
    let id = app.document_state.projects[0].id;
    let command = signex_engine::ProjectTaskCommand::Add {
        text: text.to_string(),
        target: None,
    };
    assert_eq!(
        app.document_state.apply_project_task(id, &command),
        Ok(true)
    );
}

/// D7: a step on the project's own history changes the project file's
/// revision, with the project already dirty from an earlier step.
#[test]
fn a_ticket_goes_stale_when_a_project_history_step_changes_the_project() {
    let mut app = manual();
    add_task(&mut app, "first");
    let mut answer = ask_color(&mut app, "b.snxsch");
    let ticket = the_ticket(&app);
    add_task(&mut app, "second");

    allow(&mut app, ticket);

    refused_by(&read(&mut answer), RuleId::ConsentStale);
    assert_eq!(net_colors(&app, "b.snxsch"), 0, "nothing ran");
}

/// Run `id` with `operands` as a headless run does, its tasks driven.
fn headless(app: &mut Signex, id: &str, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new(id).expect("an id");
    let args = CommandArgs::parse_operands(&command, operands).expect("operands");
    let (outcome, task) = app.run_headless_command_in_test(&command, args);
    TaskDriver::new().settle(app, task).expect("settles");
    outcome
}

fn document(path: &std::path::Path) -> String {
    format!("document={}", path.display())
}

/// The fixture's project in `dir`, in Manual mode, with the block diagram
/// `System.snxblk` in its folder, saved.
fn manual_with_diagram(dir: &std::path::Path) -> (Signex, std::path::PathBuf) {
    let mut app = app_in(dir);
    crate::test_adapter::saves_to_disk(&mut app);
    app.agent.permission.project_modes.clear();
    app.document_state.active_project = Some(app.document_state.projects[0].id);
    let CommandOutcome::Answered(made) = headless(&mut app, "new_block_diagram", &["name=System"])
    else {
        panic!("the diagram is made");
    };
    let diagram = std::path::PathBuf::from(made["path"].as_str().expect("a path"));
    let _saved = headless(&mut app, "save_document", &[&document(&diagram)]);
    assert!(!app.document_state.is_document_dirty(&diagram), "saved");
    (app, diagram)
}

fn add_block(app: &mut Signex, diagram: &std::path::Path, name: &str) {
    let name = format!("name={name}");
    let added = headless(app, "block_add", &[&document(diagram), &name]);
    assert!(matches!(added, CommandOutcome::Answered(_)), "{added:?}");
}

/// The agent's `block_add` on `diagram`; in Manual it waits for the person.
fn ask_block_add(app: &mut Signex, diagram: &std::path::Path) -> oneshot::Receiver<String> {
    let args = json!({"document": diagram.display().to_string(), "name": "Agent"});
    let text = line(app, "block_add", args);
    let (reply, answer) = AgentReply::channel();
    let call = AgentCall {
        pid: Some(PID),
        input: Input::Line(text),
        reply,
    };
    let _task = app.update(Message::Agent(AgentMsg::Request(call)));
    answer
}

fn blocks(app: &Signex, diagram: &std::path::Path) -> usize {
    let editor = &app.document_state.block_diagrams.editors[diagram];
    editor.diagram.blocks.len()
}

/// D10 in SS-0b: a block diagram in the project's folder is one of its
/// documents, the one the request names included, so a change to it while
/// the request waits makes the ticket stale.
#[test]
fn a_ticket_goes_stale_when_a_block_diagram_of_the_project_changes() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, diagram) = manual_with_diagram(dir.path());
    let mut answer = ask_block_add(&mut app, &diagram);
    let ticket = the_ticket(&app);
    add_block(&mut app, &diagram, "Person");

    allow(&mut app, ticket);

    refused_by(&read(&mut answer), RuleId::ConsentStale);
    assert_eq!(blocks(&app, &diagram), 1, "only the person's block");
}

/// D7: an edit that leaves a document clean again still changes it, so its
/// revision moves on and never comes back: the ticket is stale.
#[test]
fn a_ticket_goes_stale_when_a_document_is_edited_back_to_its_file() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, diagram) = manual_with_diagram(dir.path());
    add_block(&mut app, &diagram, "Person");
    let mut answer = ask_block_add(&mut app, &diagram);
    let ticket = the_ticket(&app);
    let _undone = headless(&mut app, "undo", &[&document(&diagram)]);
    assert!(
        !app.document_state.is_document_dirty(&diagram),
        "clean again"
    );

    allow(&mut app, ticket);

    refused_by(&read(&mut answer), RuleId::ConsentStale);
    assert_eq!(blocks(&app, &diagram), 0, "nothing ran");
}

/// Control: with nothing changed meanwhile the request on the diagram runs.
#[test]
fn a_request_on_a_block_diagram_runs_when_nothing_changed_meanwhile() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, diagram) = manual_with_diagram(dir.path());
    let mut answer = ask_block_add(&mut app, &diagram);
    let ticket = the_ticket(&app);

    allow(&mut app, ticket);

    let reply = read(&mut answer);
    assert_ne!(reply["status"], "refused", "{reply}");
    assert_eq!(blocks(&app, &diagram), 1, "the agent's block");
}

/// D7: a discard takes a document's unsaved content away, a change, so a
/// ticket asked while it was dirty goes stale. Here a block diagram whose
/// restore could not be read back is let go, the project still open.
#[test]
fn a_ticket_goes_stale_when_a_dirty_block_diagram_is_discarded() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, diagram) = manual_with_diagram(dir.path());
    add_block(&mut app, &diagram, "Person");
    let sheet = dir.path().join("b.snxsch");
    let before = colors_on(&app, &sheet);
    let mut answer = ask_color_on(&mut app, &sheet);
    let ticket = the_ticket(&app);
    app.document_state.drop_block_diagram(&diagram);

    allow(&mut app, ticket);

    refused_by(&read(&mut answer), RuleId::ConsentStale);
    assert_eq!(colors_on(&app, &sheet), before, "nothing ran");
}

/// D7: Discard All's per-file discard of a dirty sheet is a change too.
#[test]
fn a_ticket_goes_stale_when_a_dirty_sheet_is_discarded() {
    let mut app = manual();
    let a = path("a.snxsch");
    let junction = signex_types::schematic::Junction {
        uuid: uuid::Uuid::now_v7(),
        position: signex_types::schematic::Point::new(1.0, 1.0),
        ..Default::default()
    };
    let engine = app.document_state.engines.get_mut(&a).expect("a is open");
    engine
        .execute(signex_engine::Command::PlaceJunction { junction })
        .expect("an edit");
    app.document_state.mark_document_dirty(&a);
    let mut answer = ask_color(&mut app, "b.snxsch");
    let ticket = the_ticket(&app);
    let _discarded = app.discard_document_draft(&a);

    allow(&mut app, ticket);

    refused_by(&read(&mut answer), RuleId::ConsentStale);
    assert_eq!(net_colors(&app, "b.snxsch"), 0, "nothing ran");
}

fn tab_of(app: &Signex, path: &std::path::Path) -> usize {
    let mut tabs = app.document_state.tabs.iter();
    tabs.position(|tab| tab.path == path).expect("a tab")
}

/// The sheet fixture `id` as a Reload or a History restore reads it back,
/// now on A3.
fn restored_sheet(id: u128) -> crate::app::restore_job::RestoreJobDocument {
    let mut sheet = crate::app::command::queries::tests::sheet(id);
    sheet.paper_size = "A3".to_string();
    crate::app::restore_job::RestoreJobDocument::Schematic(Box::new(sheet))
}

/// D7: a Reload or History restore of the active sheet installs a new
/// engine with other content: a change.
#[test]
fn a_ticket_goes_stale_when_the_active_sheet_is_restored() {
    let mut app = manual();
    let mut answer = ask_color(&mut app, "b.snxsch");
    let ticket = the_ticket(&app);
    let b = tab_of(&app, &path("b.snxsch"));
    assert_eq!(b, app.document_state.active_tab, "b is in view");
    let _task = app.apply_reloaded(b, Ok(restored_sheet(super::SHEET_B)), None);

    allow(&mut app, ticket);

    refused_by(&read(&mut answer), RuleId::ConsentStale);
    assert_eq!(net_colors(&app, "b.snxsch"), 0, "nothing ran");
}

/// D7: the same for a sheet behind another tab.
#[test]
fn a_ticket_goes_stale_when_a_sheet_behind_a_tab_is_restored() {
    let mut app = manual();
    let mut answer = ask_color(&mut app, "b.snxsch");
    let ticket = the_ticket(&app);
    let a = tab_of(&app, &path("a.snxsch"));
    let _task = app.apply_reloaded(a, Ok(restored_sheet(super::SHEET_A)), None);

    allow(&mut app, ticket);

    refused_by(&read(&mut answer), RuleId::ConsentStale);
    assert_eq!(net_colors(&app, "b.snxsch"), 0, "nothing ran");
}

/// D7: a step of a sheet's engine that no edit path notes is a change once
/// the update it ran in ends, even when the sheet closes, clean again,
/// before the answer.
#[test]
fn a_ticket_goes_stale_when_a_sheet_steps_and_closes_before_the_answer() {
    let mut app = manual();
    let mut answer = ask_color(&mut app, "b.snxsch");
    let ticket = the_ticket(&app);
    let a = path("a.snxsch");
    let junction = signex_types::schematic::Junction {
        uuid: uuid::Uuid::now_v7(),
        position: signex_types::schematic::Point::new(1.0, 1.0),
        ..Default::default()
    };
    let engine = app.document_state.engines.get_mut(&a).expect("a is open");
    let step = signex_engine::Command::PlaceJunction { junction };
    engine.execute(step).expect("a step");
    engine.undo().expect("undone");
    let _task = app.update(Message::noop());
    let _closed = app.close_tab_parking_dirty(tab_of(&app, &a));
    assert!(!app.document_state.engines.contains_key(&a), "closed");

    allow(&mut app, ticket);

    refused_by(&read(&mut answer), RuleId::ConsentStale);
    assert_eq!(net_colors(&app, "b.snxsch"), 0, "nothing ran");
}

/// The fixture's project in `dir`, in Manual mode, with its empty board
/// `P.snxpcb` open behind `b`.
fn manual_with_board(dir: &std::path::Path) -> (Signex, std::path::PathBuf) {
    let mut app = app_in(dir);
    app.agent.permission.project_modes.clear();
    let board = dir.join("P.snxpcb");
    let empty = signex_types::project::SetupProfile::Standard
        .pcb(4)
        .new_board();
    app.open_pcb_tab(board.clone(), "P.snxpcb".to_string(), empty);
    app.document_state.projects[0].data.pcb_file = Some("P.snxpcb".to_string());
    let project = app.document_state.projects[0].id;
    for tab in &mut app.document_state.tabs {
        tab.project_id = Some(project);
    }
    super::fixture::activate(&mut app, &dir.join("b.snxsch"));
    (app, board)
}

/// D7: a step on the project's board changes it.
#[test]
fn a_ticket_goes_stale_when_the_projects_board_steps() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, board) = manual_with_board(dir.path());
    let sheet = dir.path().join("b.snxsch");
    let before = colors_on(&app, &sheet);
    let mut answer = ask_color_on(&mut app, &sheet);
    let ticket = the_ticket(&app);
    let engine = app.document_state.board_engine(&board).expect("the board");
    let mut options = engine.board().options.clone();
    options
        .guides
        .push(signex_types::pcb_options::BoardGuide::new(
            uuid::Uuid::from_u128(0xB0),
            signex_types::pcb_options::GuideKind::Vertical,
            signex_types::pcb::Point::new(10.0, 0.0),
        ));
    let step = signex_engine::pcb::BoardCommand::SetBoardOptions {
        options: Box::new(options),
    };
    let stepped = app.document_state.execute_board(&board, vec![step], None);
    assert!(stepped.is_ok_and(|patches| !patches.is_empty()), "a step");

    allow(&mut app, ticket);

    refused_by(&read(&mut answer), RuleId::ConsentStale);
    assert_eq!(colors_on(&app, &sheet), before, "nothing ran");
}

/// D7: a History restore of the project's board replaces its content.
#[test]
fn a_ticket_goes_stale_when_the_projects_board_is_restored() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, board) = manual_with_board(dir.path());
    let sheet = dir.path().join("b.snxsch");
    let before = colors_on(&app, &sheet);
    let mut answer = ask_color_on(&mut app, &sheet);
    let ticket = the_ticket(&app);
    let restored = signex_types::project::SetupProfile::Standard
        .pcb(2)
        .new_board();
    let restored = crate::app::restore_job::RestoreJobDocument::Pcb(Box::new(restored));
    let _task = app.apply_reloaded(tab_of(&app, &board), Ok(restored), None);

    allow(&mut app, ticket);

    refused_by(&read(&mut answer), RuleId::ConsentStale);
    assert_eq!(colors_on(&app, &sheet), before, "nothing ran");
}

/// An output job of one profile that validates first.
fn validating_job() -> signex_types::output_job::OutputJob {
    use signex_types::output_job::{JobOutput, JobProfile, OutputJob, OutputKind};
    let mut release = JobProfile::new("Release", vec!["PDF".into()]);
    release.validate = true;
    OutputJob {
        default_profile: Some("Release".into()),
        outputs: vec![JobOutput::new("PDF", OutputKind::SchematicPdf)],
        profiles: vec![release],
        ..OutputJob::default()
    }
}

/// D7: a run from the window is kept in its job's history, which is part of
/// the job document.
#[test]
fn a_ticket_goes_stale_when_a_run_of_the_projects_job_is_kept() {
    use crate::app::output_job::{RunMsg, ValidateOutcome};
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = app_in(dir.path());
    app.agent.permission.project_modes.clear();
    let job = dir.path().join("fab.snxout");
    let content = validating_job();
    crate::app::output_job::file::write_output_job(&job, &content).expect("the job file");
    app.document_state.output_jobs.insert(job.clone(), content);
    let sheet = dir.path().join("b.snxsch");
    let before = colors_on(&app, &sheet);
    let mut answer = ask_color_on(&mut app, &sheet);
    let ticket = the_ticket(&app);
    let _validating = app.start_tab_run(&job, false);
    let run = (app.output_jobs().runs.running(&job)).expect("a run").id;
    let outcome = ValidateOutcome::with_errors(1, Vec::new(), Vec::new());
    let validated = RunMsg::Validated {
        run,
        outcome: std::sync::Arc::new(outcome),
    };
    let _stopped = app.update(Message::from(validated));
    assert!(app.output_jobs().runs.running(&job).is_none(), "it ended");

    allow(&mut app, ticket);

    refused_by(&read(&mut answer), RuleId::ConsentStale);
    assert_eq!(colors_on(&app, &sheet), before, "nothing ran");
}

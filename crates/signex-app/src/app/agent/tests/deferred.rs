//! #2199 (decision comment 6771692137): an agent request whose edit reads the
//! disk is answered when the edit has run on its reads, not when it arrives.

use serde_json::json;

use super::{AgentCall, AgentMsg, AgentReply, Input, app_in, line};
use crate::app::Message;

#[test]
fn a_request_that_reads_the_disk_is_answered_after_its_edit_ran() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let file = "b.snxsch";
    let doc = dir.path().join(file).display().to_string();
    let started = revision_in(&app, dir.path(), file);
    // The link check of a sheet symbol's file is read off the UI thread.
    let edits = json!([{"id": "place_sheet_symbol", "args": {
        "start": "100,100", "end": "120,120", "name": "Child", "file": "child.snxsch"
    }}]);
    let text = line(
        &app,
        "apply_edits",
        json!({"document": doc, "expect_revision": started, "edits": edits}),
    );
    let (reply, mut answer) = AgentReply::channel();
    let call = AgentCall {
        pid: Some(4243),
        input: Input::Line(text),
        reply,
    };
    let task = app.update(Message::Agent(AgentMsg::Request(call)));
    assert_eq!(
        answer.try_recv().expect("the reply is kept"),
        None,
        "no reply before the reads land"
    );
    assert_eq!(
        revision_in(&app, dir.path(), file),
        started,
        "nothing ran yet"
    );

    crate::task_driver::TaskDriver::new()
        .settle(&mut app, task)
        .expect("the reads land");
    let reply = answer
        .try_recv()
        .expect("the reply was sent")
        .expect("answered once the edit ran");
    let reply: serde_json::Value = serde_json::from_str(&reply).expect("JSON");
    assert_eq!(reply["status"], "answered", "{reply}");
    assert_eq!(reply["data"]["changed"], true, "{reply}");
    assert_eq!(reply["changed"], json!([doc]), "{reply}");
    assert!(revision_in(&app, dir.path(), file) > started);
}

/// What happens while a request waits for its reads is not in its reply:
/// neither a document changed meanwhile nor a Messages line logged meanwhile.
#[test]
fn a_waiting_reply_reports_only_what_its_own_edit_did() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let b = dir.path().join("b.snxsch");
    let edits = json!([{"id": "place_sheet_symbol", "args": {
        "start": "100,100", "end": "120,120", "name": "Child", "file": "child.snxsch"
    }}]);
    let text = line(
        &app,
        "apply_edits",
        json!({"document": b.display().to_string(), "expect_revision": revision_in(&app, dir.path(), "b.snxsch"), "edits": edits}),
    );
    let (reply, mut answer) = AgentReply::channel();
    let call = AgentCall {
        pid: Some(4244),
        input: Input::Line(text),
        reply,
    };
    let waiting = app.update(Message::Agent(AgentMsg::Request(call)));

    // While the first one's reads run, a sheet of no project changes and
    // Messages gets a line that is not the waiting edit's.
    let loose = dir.path().join("elsewhere").join("loose.snxsch");
    crate::app::handlers::editing_commands::net_color_driver::add_sheet_with(
        &mut app,
        &loose,
        signex_types::schematic::SchematicSheet::default(),
    );
    let junction = signex_types::schematic::Junction {
        uuid: uuid::Uuid::now_v7(),
        position: signex_types::schematic::Point::new(1.0, 1.0),
        ..Default::default()
    };
    app.document_state
        .engines
        .get_mut(&loose)
        .unwrap()
        .execute(signex_engine::Command::PlaceJunction { junction })
        .expect("an edit elsewhere");
    crate::diagnostics::log_info("meanwhile, pid 42990 did something else");

    crate::task_driver::TaskDriver::new()
        .settle(&mut app, waiting)
        .expect("the reads land");
    let reply = answer.try_recv().unwrap().expect("answered");
    let reply: serde_json::Value = serde_json::from_str(&reply).expect("JSON");
    assert_eq!(reply["status"], "answered", "{reply}");
    assert_eq!(
        reply["changed"],
        json!([b.display().to_string()]),
        "{reply}"
    );
    let lines = reply["messages"].to_string();
    assert!(!lines.contains("pid 42990"), "{lines}");
}

/// Turning agent connections off while a request waits for its reads stops
/// it: the reply is refused, as a new request would be, and nothing applies.
#[test]
fn a_waiting_request_is_refused_once_agent_connections_are_turned_off() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let file = "b.snxsch";
    let doc = dir.path().join(file).display().to_string();
    let started = revision_in(&app, dir.path(), file);
    let edits = json!([{"id": "place_sheet_symbol", "args": {
        "start": "100,100", "end": "120,120", "name": "Child", "file": "child.snxsch"
    }}]);
    let text = line(
        &app,
        "apply_edits",
        json!({"document": doc, "expect_revision": started, "edits": edits}),
    );
    let (reply, mut answer) = AgentReply::channel();
    let call = AgentCall {
        pid: Some(4245),
        input: Input::Line(text),
        reply,
    };
    let task = app.update(Message::Agent(AgentMsg::Request(call)));
    app.ui_state.agent_connections_enabled = false;
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, task)
        .expect("the reads land");
    let reply = answer.try_recv().unwrap().expect("answered");
    let reply: serde_json::Value = serde_json::from_str(&reply).expect("JSON");
    assert_eq!(reply["status"], "refused", "{reply}");
    assert_eq!(reply["reason"], "agent connections are off", "{reply}");
    assert_eq!(revision_in(&app, dir.path(), file), started);
}

/// Connections turned off and on again while a request waits give the app a
/// new token: the request's token no longer opens it.
#[test]
fn a_waiting_request_is_refused_once_the_session_token_changed() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let file = "b.snxsch";
    let doc = dir.path().join(file).display().to_string();
    let started = revision_in(&app, dir.path(), file);
    let edits = json!([{"id": "place_sheet_symbol", "args": {
        "start": "100,100", "end": "120,120", "name": "Child", "file": "child.snxsch"
    }}]);
    let text = line(
        &app,
        "apply_edits",
        json!({"document": doc, "expect_revision": started, "edits": edits}),
    );
    let (reply, mut answer) = AgentReply::channel();
    let call = AgentCall {
        pid: Some(4246),
        input: Input::Line(text),
        reply,
    };
    let task = app.update(Message::Agent(AgentMsg::Request(call)));
    app.agent.rotate_ids();
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, task)
        .expect("the reads land");
    let reply = answer.try_recv().unwrap().expect("answered");
    let reply: serde_json::Value = serde_json::from_str(&reply).expect("JSON");
    assert_eq!(reply["status"], "refused", "{reply}");
    assert_eq!(
        reply["reason"], "the session token is missing or wrong",
        "{reply}"
    );
    assert_eq!(revision_in(&app, dir.path(), file), started);
}

/// A request that waited is journaled when its edit runs, once, as one that
/// did not wait: the outcome and revisions of that run, not of the wait.
#[test]
fn a_waiting_request_is_journaled_once_when_its_edit_ran() {
    use crate::app::agent::journal::tests_support::sink_read;
    use crate::app::agent::journal::{EditEntry, Journal, Report};
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    crate::app::agent::journal::tests_support::journals_on(&mut app);
    let file = "b.snxsch";
    let doc = dir.path().join(file).display().to_string();
    let started = revision_in(&app, dir.path(), file);
    let edits = json!([{"id": "place_sheet_symbol", "args": {
        "start": "100,100", "end": "120,120", "name": "Child", "file": "child.snxsch"
    }}]);
    let text = line(
        &app,
        "apply_edits",
        json!({"document": doc, "expect_revision": started, "edits": edits}),
    );
    let (reply, mut answer) = AgentReply::channel();
    let call = AgentCall {
        pid: Some(4247),
        input: Input::Line(text),
        reply,
    };
    let task = app.update(Message::Agent(AgentMsg::Request(call)));
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, task)
        .expect("the reads land");
    let reply = answer.try_recv().unwrap().expect("answered");
    let reply: serde_json::Value = serde_json::from_str(&reply).expect("JSON");
    assert_eq!(reply["status"], "answered", "{reply}");

    let journal = dir.path().join(".signex").join(Journal::Edits.file_name());
    let report: Report<EditEntry> = sink_read(&journal).expect("the journal");
    let entries = report.entries;
    assert_eq!(entries.len(), 1, "{entries:?}");
    let entry = &entries[0];
    assert_eq!(entry.command, "apply_edits");
    assert_eq!(entry.outcome, "ran", "{entry:?}");
    assert_eq!(entry.pid, Some(4247));
    assert_eq!(entry.revision_before, Some(started));
    assert_eq!(
        entry.revision_after,
        Some(revision_in(&app, dir.path(), file))
    );
    assert_eq!(entry.group, reply["data"]["group"].as_u64(), "{reply}");
}

/// A waiting request turned away when its reads land is an access event, as
/// the same refusal at request time is, and has no edit line.
#[test]
fn a_waiting_request_refused_at_the_gate_is_in_the_access_journal() {
    use crate::app::agent::journal::tests_support::sink_read;
    use crate::app::agent::journal::{AccessEntry, Journal, Report};
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    crate::app::agent::journal::tests_support::journals_on(&mut app);
    let file = "b.snxsch";
    let doc = dir.path().join(file).display().to_string();
    let edits = json!([{"id": "place_sheet_symbol", "args": {
        "start": "100,100", "end": "120,120", "name": "Child", "file": "child.snxsch"
    }}]);
    let text = line(
        &app,
        "apply_edits",
        json!({"document": doc, "expect_revision": revision_in(&app, dir.path(), file), "edits": edits}),
    );
    let (reply, mut answer) = AgentReply::channel();
    let call = AgentCall {
        pid: Some(4248),
        input: Input::Line(text),
        reply,
    };
    let task = app.update(Message::Agent(AgentMsg::Request(call)));
    app.ui_state.agent_connections_enabled = false;
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, task)
        .expect("the reads land");
    let reply = answer.try_recv().unwrap().expect("answered");
    assert!(reply.contains("agent connections are off"), "{reply}");

    let signex = dir.path().join(".signex");
    let access: Report<AccessEntry> =
        sink_read(&signex.join(Journal::Access.file_name())).expect("the access journal");
    let refused: Vec<_> = access
        .entries
        .iter()
        .filter(|e| e.event == "refused" && e.mode == "socket")
        .collect();
    assert_eq!(refused.len(), 1, "{:?}", access.entries);
    assert_eq!(refused[0].pid, Some(4248));
    assert_eq!(
        refused[0].reason.as_deref(),
        Some("agent connections are off")
    );
    assert!(
        !signex.join(Journal::Edits.file_name()).exists(),
        "an edit that never ran has no edit line"
    );
}

/// An `apply_edits` request on `b.snxsch` whose edit reads the disk, sent as
/// `pid` with the project in `mode`: where its reply arrives and the task
/// that loads its reads.
fn send_reading_edit(
    app: &mut crate::app::Signex,
    dir: &std::path::Path,
    pid: u32,
    mode: crate::keymap::permission::AgentPermissionMode,
) -> (
    iced::futures::channel::oneshot::Receiver<String>,
    iced::Task<Message>,
) {
    let project = dir.join("P.snxprj");
    app.agent.permission.project_modes.insert(project, mode);
    let doc = dir.join("b.snxsch").display().to_string();
    let edits = json!([{"id": "place_sheet_symbol", "args": {
        "start": "100,100", "end": "120,120", "name": "Child", "file": "child.snxsch"
    }}]);
    let started = revision_in(app, dir, "b.snxsch");
    let text = line(
        app,
        "apply_edits",
        json!({"document": doc, "expect_revision": started, "edits": edits}),
    );
    let (reply, answer) = AgentReply::channel();
    let call = AgentCall {
        pid: Some(pid),
        input: Input::Line(text),
        reply,
    };
    let task = app.update(Message::Agent(AgentMsg::Request(call)));
    (answer, task)
}

fn settled_reply(
    app: &mut crate::app::Signex,
    task: iced::Task<Message>,
    answer: &mut iced::futures::channel::oneshot::Receiver<String>,
) -> serde_json::Value {
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the reads land");
    let reply = answer.try_recv().unwrap().expect("answered");
    serde_json::from_str(&reply).expect("JSON")
}

/// #3684: an edit let in by Auto-edit meets the mode again when its reads
/// land. Set to Plan meanwhile, it is refused as a new request would be, an
/// access line and no edit line, and nothing applies.
#[test]
fn a_waiting_edit_is_refused_when_the_mode_became_plan_before_its_reads_land() {
    use crate::app::agent::journal::tests_support::sink_read;
    use crate::app::agent::journal::{AccessEntry, Journal, Report};
    use crate::keymap::permission::AgentPermissionMode as Mode;
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    crate::app::agent::journal::tests_support::journals_on(&mut app);
    let started = revision_in(&app, dir.path(), "b.snxsch");
    let (mut answer, task) = send_reading_edit(&mut app, dir.path(), 4249, Mode::AutoEdit);
    let project = dir.path().join("P.snxprj");
    app.agent
        .permission
        .project_modes
        .insert(project, Mode::Plan);

    let reply = settled_reply(&mut app, task, &mut answer);

    assert_eq!(reply["status"], "refused", "{reply}");
    assert_eq!(revision_in(&app, dir.path(), "b.snxsch"), started);
    let (mut fresh, task) = send_reading_edit(&mut app, dir.path(), 4252, Mode::Plan);
    let fresh = settled_reply(&mut app, task, &mut fresh);
    assert_eq!(fresh["status"], "refused", "{fresh}");
    assert_eq!(reply["reason"], fresh["reason"], "as a new request is");

    let signex = dir.path().join(".signex");
    let access: Report<AccessEntry> =
        sink_read(&signex.join(Journal::Access.file_name())).expect("the access journal");
    let refused: Vec<_> = access
        .entries
        .iter()
        .filter(|e| e.event == "refused" && e.mode == "socket" && e.pid == Some(4249))
        .collect();
    assert_eq!(refused.len(), 1, "{:?}", access.entries);
    assert_eq!(refused[0].reason.as_deref(), reply["reason"].as_str());
    assert!(
        !signex.join(Journal::Edits.file_name()).exists(),
        "an edit that never ran has no edit line"
    );
}

/// #3684 control: with the mode unchanged, Auto-edit's waiting edit runs when
/// its reads land.
#[test]
fn a_waiting_edit_runs_when_the_mode_is_unchanged() {
    use crate::keymap::permission::AgentPermissionMode as Mode;
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let started = revision_in(&app, dir.path(), "b.snxsch");
    let (mut answer, task) = send_reading_edit(&mut app, dir.path(), 4250, Mode::AutoEdit);

    let reply = settled_reply(&mut app, task, &mut answer);

    assert_eq!(reply["status"], "answered", "{reply}");
    assert!(revision_in(&app, dir.path(), "b.snxsch") > started);
}

/// #3684: the person's Allow answers this very request. When it then waits
/// for its reads under a mode that still asks (Manual), it is not asked
/// again: it runs once its reads land.
#[test]
fn an_approved_edit_waiting_for_its_reads_is_not_asked_again() {
    use crate::app::agent::ApprovalAnswer;
    use crate::keymap::permission::AgentPermissionMode as Mode;
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let started = revision_in(&app, dir.path(), "b.snxsch");
    let (mut answer, _parked) = send_reading_edit(&mut app, dir.path(), 4251, Mode::Manual);
    let ticket = *app.agent.permission.pending.keys().next().expect("it asks");
    let answer_given = ApprovalAnswer::Allow;
    let task = app.update(Message::Agent(AgentMsg::ApprovalAnswered {
        ticket,
        answer: answer_given,
    }));

    let reply = settled_reply(&mut app, task, &mut answer);

    assert_eq!(reply["status"], "answered", "{reply}");
    assert!(app.agent.permission.pending.is_empty(), "not asked twice");
    assert!(revision_in(&app, dir.path(), "b.snxsch") > started);
}

/// #3792: a request run again after its read that waits once more keeps its
/// caller waiting, and the reply is the outcome of that second wait, never
/// "unexpected outcome Deferred". `block_add` is run again on a second
/// diagram that is not open either, so it reads that one and waits for it.
#[test]
fn a_request_that_waits_again_after_its_read_is_answered_with_the_final_outcome() {
    use crate::app::block_diagram::BlockDiagramMsg;
    use crate::app::command::CommandArgs;
    use crate::task_driver::TaskDriver;
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    app.document_state.active_project = Some(app.document_state.projects[0].id);
    let corpus = |name: &str| {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        root.join("../signex-types/tests/corpus/block_diagram")
            .join(name)
    };
    let (first, second) = (
        dir.path().join("first.snxblk"),
        dir.path().join("second.snxblk"),
    );
    std::fs::copy(corpus("dcdc-buck.snxblk"), &first).expect("copy the first diagram");
    std::fs::copy(corpus("empty.snxblk"), &second).expect("copy the second diagram");
    let args = json!({"document": first.display().to_string(), "name": "Sensor"});
    let super::Pending { task, mut answer } = super::call_pending(&mut app, "block_add", args);
    assert_eq!(answer.try_recv().expect("the reply is kept"), None);

    let block_add = crate::keymap::AppCommandId::new("block_add").expect("a catalog id");
    let document = format!("document={}", second.display());
    let again = CommandArgs::parse_operands(&block_add, &[document.as_str(), "name=Sensor"])
        .expect("operands parse");
    let landed = TaskDriver::new().outputs(task).expect("the read lands");
    let mut next = Vec::new();
    for message in landed {
        let message = match message {
            Message::BlockDiagram(BlockDiagramMsg::ReadForCommand {
                path,
                result,
                mut rerun,
            }) => {
                rerun.waiting.args = again.clone();
                Message::BlockDiagram(BlockDiagramMsg::ReadForCommand {
                    path,
                    result,
                    rerun,
                })
            }
            message => message,
        };
        next.push(app.update(message));
    }
    assert_eq!(
        answer.try_recv().expect("the reply is kept"),
        None,
        "still waiting for the second read"
    );
    TaskDriver::new()
        .settle(&mut app, iced::Task::batch(next))
        .expect("the second read lands");

    let reply = answer
        .try_recv()
        .expect("the reply was sent")
        .expect("answered once the second read landed");
    let reply: serde_json::Value = serde_json::from_str(&reply).expect("JSON");
    assert_eq!(reply["status"], "answered", "{reply}");
    let id = reply["data"]["id"].as_str().expect("the new block's id");
    let editor = &app.document_state.block_diagrams.editors[&second];
    assert!(editor.diagram.blocks.iter().any(|b| b.id.to_string() == id));
}

/// #4075: a command other than `apply_edits` that waited for its reads names
/// the undo group its run made in its reply, is recorded as the client's
/// step, and `revert` takes it back. `change_component` names its document
/// and reads the library row it swaps to off the UI thread; a placement does
/// not reach the channel outside `apply_edits` (#2199).
#[test]
fn a_command_that_waited_for_its_reads_names_its_group_and_reverts() {
    use crate::app::command::part_operand_tests::{library, place};
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let lib = library();
    app.library
        .open_library(lib.snxlib.clone())
        .expect("mount library");
    // The project lists the library, so the channel's scope (#3571) holds it.
    let listed = super::library_scope::entry(&lib.snxlib.display().to_string(), lib.id);
    app.document_state.projects[0].data.libraries = vec![listed];
    let b = dir.path().join("b.snxsch");
    let doc = b.display().to_string();
    // Its child `power.snxsch` is open (empty), so every sheet of the project
    // is open, as changing a part needs (#2199).
    let person = app.document_state.active_path.clone().expect("a sheet");
    let child = dir.path().join("power.snxsch");
    let empty = signex_types::schematic::SchematicSheet {
        uuid: crate::app::command::queries::tests::uid(super::SHEET_B + 51),
        ..Default::default()
    };
    super::fixture::add_sheet_with(&mut app, &child, empty);
    app.document_state.mark_document_clean(&child);
    super::fixture::activate(&mut app, &person);
    // The person places U1 on `b` from the row `SNX-TWO`, clear of the
    // fixture's wires (`WIRE_B` ends at 10,10, where pin 1 would land).
    let at = signex_types::schematic::Point::new(100.0, 100.0);
    let placed = place(&mut app, &lib, at, &[]);
    assert!(
        matches!(placed, crate::app::command::CommandOutcome::Answered(_)),
        "{placed:?}"
    );
    let row_of = |app: &crate::app::Signex| {
        let sheet = app.document_state.engines[&b].document();
        let u1 = sheet.symbols.iter().find(|s| s.library_id == Some(lib.id));
        u1.map(|s| (s.uuid, s.row_id)).expect("U1 is on the sheet")
    };
    let (u1, before) = row_of(&app);

    let args = json!({
        "document": doc, "id": u1.to_string(),
        "library": lib.id.to_string(), "part": "SNX-TWO-B"
    });
    let super::Pending { task, mut answer } =
        super::call_pending(&mut app, "change_component", args);
    assert_eq!(
        answer.try_recv().expect("the reply is kept"),
        None,
        "it waits for its reads"
    );
    assert_eq!(row_of(&app).1, before, "nothing ran yet");
    let reply = settled_reply(&mut app, task, &mut answer);
    assert!(
        reply["status"] == "ran" || reply["status"] == "answered",
        "{reply}"
    );
    assert_eq!(reply["data"]["changed"], true, "{reply}");
    assert_eq!(
        reply["events"][0]["cause"], "edit",
        "its own events: {reply}"
    );
    let group = reply["data"]["group"].as_u64().expect("the group is named");
    let id = signex_engine::UndoGroupId::new(group);
    let labels = &app.document_state.agent_edits.labels;
    assert!(labels.contains_key(&id), "recorded as the client's step");
    assert_ne!(row_of(&app).1, before, "U1 is the other row now");

    // A revert waits while the person draws on the sheet; the fixture's wire
    // on `b` is ended first, as provenance.rs does.
    super::end_the_wire(&mut app);
    let reverted = super::call(&mut app, "revert", json!({"document": doc, "group": group}));
    assert_eq!(reverted["data"]["reverted"], true, "{reverted}");
    assert_eq!(row_of(&app).1, before, "the sheet is as it was");
    assert!(!app.document_state.engines[&b].can_redo());
}

fn revision_in(app: &crate::app::Signex, dir: &std::path::Path, file: &str) -> u64 {
    app.document_state.engines[&dir.join(file)].revision()
}

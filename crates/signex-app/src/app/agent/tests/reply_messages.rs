//! #3687: an agent's reply carries the Messages lines its own request
//! caused, never what another request, the person or a background job
//! logged while it waited.

use iced::futures::channel::oneshot;
use serde_json::{Value, json};
use signex_library::FootprintFile;

use super::admission_journal::{Fixture, fixture};
use super::{AgentCall, AgentMsg, AgentReply, Input, line};
use crate::app::Message;
use crate::app::footprint_fixture_tests::{editor, one_point_footprint, open_in, point_at};
use crate::diagnostics::{DiagnosticEntry, DiagnosticLevel};
use crate::keymap::permission::AgentPermissionMode;
use crate::library::messages::{FootprintEditorMsg, LibraryMessage, PrimitiveEdit};
use crate::task_driver::{DriverLimits, TaskDriver};

/// An agent's sketch move over the socket, as process `pid` in Full auto, on
/// the loose footprint `name` in the project's folder: it applies at once
/// and waits for its solve. The task it left and where its reply arrives.
fn socket_move(
    f: &mut Fixture,
    name: &str,
    pid: u32,
) -> (iced::Task<Message>, oneshot::Receiver<String>) {
    let (footprint, point) = one_point_footprint("F");
    let path = f.dir.path().join(name);
    let text = FootprintFile::from_footprint(footprint).to_toml_string();
    std::fs::write(&path, text.expect("encode")).expect("write");
    open_in(&mut f.app, &path);
    let project = f.dir.path().join("P.snxprj");
    (f.app.agent.permission.project_modes).insert(project, AgentPermissionMode::FullAuto);
    let args = json!({"document": path.display().to_string(),
        "entity": point.0.to_string(), "by": "1,0"});
    let (reply, answer) = AgentReply::channel();
    let call = AgentCall {
        pid: Some(pid),
        input: Input::Line(line(&f.app, "footprint_sketch_move", args)),
        reply,
    };
    let task = f.app.update(Message::Agent(AgentMsg::Request(call)));
    assert_eq!(
        point_at(editor(&f.app, &path), point),
        (1.0, 0.0),
        "applied"
    );
    (task, answer)
}

/// The Messages lines a reply carries.
fn reply_lines(mut answer: oneshot::Receiver<String>) -> (Value, Vec<String>) {
    let text = answer.try_recv().unwrap().expect("answered");
    let reply: Value = serde_json::from_str(&text).expect("JSON");
    let lines = (reply["messages"].as_array().expect("messages").iter())
        .map(|line| line["message"].as_str().unwrap_or_default().to_string())
        .collect();
    (reply, lines)
}

/// Two moves wait for their solves while the person and a background job
/// log; both are then denied in one update. Each reply holds its own denial
/// line alone: not the other move's, not the person's or the job's, and not
/// the other request's own line.
#[test]
fn two_waiting_requests_each_reply_with_only_their_own_lines() {
    let mut f = fixture();
    let (first_task, first) = socket_move(&mut f, "f.snxfpt", 4351);
    let (second_task, second) = socket_move(&mut f, "g.snxfpt", 4352);
    crate::diagnostics::log_warning("reply-3687 the person, meanwhile");
    std::thread::spawn(|| crate::diagnostics::log_warning("reply-3687 a background job"))
        .join()
        .expect("the job logged");
    f.app.document_state.admission.forget_membership();

    let mut driver = TaskDriver::new();
    driver
        .settle(&mut f.app, first_task)
        .expect("the solve lands");
    driver
        .settle(&mut f.app, second_task)
        .expect("the solve lands");

    for answer in [first, second] {
        let (reply, lines) = reply_lines(answer);
        assert_eq!(reply["status"], "refused", "{reply}");
        let denials = (lines.iter())
            .filter(|line| line.contains("footprint_sketch_move") && line.contains("no-ceiling"))
            .count();
        assert_eq!(denials, 1, "its own denial alone: {lines:?}");
        assert!(
            !lines.iter().any(|line| line.contains("reply-3687")),
            "{lines:?}"
        );
        assert!(
            !lines.iter().any(|line| line.starts_with("Agent request")),
            "{lines:?}"
        );
    }
}

/// A line the solve logged on its worker came back in its answer; the
/// move that owed the solve reports it.
#[test]
fn a_line_the_solve_logged_on_its_worker_reaches_the_moves_reply() {
    let mut f = fixture();
    super::owed_sketch::restore_ceiling(&mut f.app);
    let (task, answer) = socket_move(&mut f, "f.snxfpt", 4353);
    let mut driver = TaskDriver::new();
    let landed = driver.outputs(task).expect("the solve answers");
    let worker_line = DiagnosticEntry {
        id: 0,
        level: DiagnosticLevel::Warning,
        code: "SIGNEX-SKETCH".into(),
        message: "reply-3687 the solver's warning".into(),
        at: chrono::Utc::now(),
        link: None,
        document: None,
        object: None,
    };

    for mut message in landed {
        if let Message::Library(LibraryMessage::PrimitiveEditorEvent {
            msg: PrimitiveEdit::Footprint(FootprintEditorMsg::SketchSolved { logged, .. }),
            ..
        }) = &mut message
        {
            *logged = std::sync::Arc::new(vec![worker_line.clone()]);
        }
        driver.send(&mut f.app, message).expect("the solve lands");
    }

    let (reply, lines) = reply_lines(answer);
    assert!(
        lines
            .iter()
            .any(|line| line == "reply-3687 the solver's warning"),
        "{reply}"
    );
}

fn is_sketch_solved(message: &Message) -> bool {
    matches!(
        message,
        Message::Library(LibraryMessage::PrimitiveEditorEvent {
            msg: PrimitiveEdit::Footprint(FootprintEditorMsg::SketchSolved { .. }),
            ..
        })
    )
}

/// #3905: a journal write that lands while the move's solve is still owed
/// meets no readmission, so it leaves no admission line that lands as one
/// more journal write. Its chain ends, and the solve landing after it
/// answers the move. Before, the two fed each other until the solve landed,
/// and the test above hung whenever a journal write finished first.
#[test]
fn a_journal_write_landing_before_the_solve_ends_its_chain() {
    let mut f = fixture();
    super::owed_sketch::restore_ceiling(&mut f.app);
    let (task, answer) = socket_move(&mut f, "f.snxfpt", 4354);
    let mut driver = TaskDriver::new();
    let landed = driver.outputs(task).expect("the solve answers");
    let (solved, written): (Vec<Message>, Vec<Message>) =
        landed.into_iter().partition(is_sketch_solved);
    assert_eq!(solved.len(), 1, "one solve: {written:?}");
    let drained =
        |message: &Message| matches!(message, Message::Agent(AgentMsg::JournalDrained { .. }));
    assert!(written.iter().any(drained), "a journal write: {written:?}");
    // A chain that feeds itself stops at the cap, not at the time limit.
    let capped = DriverLimits {
        max_messages: 64,
        ..driver.limits()
    };
    driver.set_limits(capped);

    for message in written {
        driver
            .send(&mut f.app, message)
            .expect("the journal write's chain ends");
    }
    for message in solved {
        driver.send(&mut f.app, message).expect("the solve lands");
    }

    let (reply, _) = reply_lines(answer);
    assert_ne!(reply["status"], "refused", "{reply}");
}

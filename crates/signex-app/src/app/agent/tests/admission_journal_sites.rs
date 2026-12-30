//! ADR-0008 D7 (SS-0b part 5, #3720): each place admission decides for a
//! request journals that decision (item 3 of the #3809 review). The gate's
//! Ask, an Ask with no document to ask about, the person's refused answer,
//! a consent ticket gone stale when the allowed request runs, and owed work
//! met again, allowed or denied.

use iced::Task;
use iced::futures::channel::oneshot;
use serde_json::json;

use super::admission_journal::{Fixture, decision, fixture};
use super::consent_project::{ask_add_line, board_in_two_projects, tab_project, waiting};
use super::owed_sketch::ceiling_trusts_at_most;
use super::{AgentCall, AgentMsg, AgentReply, Input, line};
use crate::app::agent::{ApprovalAnswer, Origin};
use crate::app::command::{CommandArgs, CommandRequest};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use crate::keymap::permission::AgentPermissionMode as Mode;

const PID: u32 = 4242;

/// The fixture in Manual mode, so an edit waits for the person.
fn manual() -> Fixture {
    let mut f = fixture();
    f.app.agent.permission.project_modes.clear();
    f
}

/// Send `args` as `id` from process 4242; the reply waits here. The task
/// the request left is run.
fn send(f: &mut Fixture, id: &str, args: serde_json::Value) -> oneshot::Receiver<String> {
    let text = line(&f.app, id, args);
    let (reply, answer) = AgentReply::channel();
    let call = AgentCall {
        pid: Some(PID),
        input: Input::Line(text),
        reply,
    };
    let task = f.app.update(Message::Agent(AgentMsg::Request(call)));
    f.driver.settle(&mut f.app, task).unwrap();
    answer
}

/// `color_net` on `b.snxsch` as the agent sends it, `color` its colour.
fn color_args(f: &Fixture, color: &str) -> serde_json::Value {
    json!({"document": f.doc("b.snxsch"), "at": [5, 0], "color": color})
}

fn the_ticket(f: &Fixture) -> u64 {
    *(f.app.agent.permission.pending.keys())
        .next()
        .expect("a request waits")
}

fn holds(f: &Fixture, command: &str, verdict: &str, rule: &str) -> bool {
    f.decisions().contains(&decision(command, verdict, rule))
}

/// The gate's Ask is a line of its own.
#[test]
fn an_ask_is_an_ask_line() {
    let mut f = manual();
    let args = color_args(&f, "#336699");

    let _answer = send(&mut f, "color_net", args);

    assert!(
        holds(&f, "color_net", "ask", "mode-asks"),
        "{:?}",
        f.decisions()
    );
}

/// An Ask with no open document to ask about is refused, and journaled as
/// the refusal it is, not as an Ask (nit of the #3809 review). The socket's
/// document gate turns such a request away first; the admission gate does
/// not count on it.
#[test]
fn an_ask_naming_no_open_document_is_journaled_as_the_refusal_it_is() {
    let mut f = manual();
    let command = AppCommandId::new("color_net").expect("an id");
    let document = format!("document={}", f.doc("missing.snxsch"));
    let operands = ["at=5,0", "color=#336699", document.as_str()];
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands");
    let request = CommandRequest::new(command, args);

    let agent = Origin::agent(Some(PID));
    let gated = (f.app).with_origin(agent, |app| app.permission_gate(&request, None));
    let task = Task::batch([
        gated.map_or_else(Task::none, |(_, task)| task),
        f.app.start_admission_lines(),
    ]);
    f.driver.settle(&mut f.app, task).unwrap();

    assert_eq!(f.decisions(), [decision("color_net", "deny", "mode-asks")]);
}

/// The person's answer that admission does not record is a deny line for
/// the person, with its rule: here someone who is not the session's member
/// answers at the window.
#[test]
fn the_persons_refused_answer_is_a_deny_line_with_its_rule() {
    let mut f = manual();
    let args = color_args(&f, "#336699");
    let _answer = send(&mut f, "color_net", args);
    let ticket = the_ticket(&f);
    f.app.configured_person = signex_io::ActorId::opaque("someone-else").expect("an id");

    let answer = ApprovalAnswer::Allow;
    let task = (f.app).update(Message::Agent(AgentMsg::ApprovalAnswered {
        ticket,
        answer,
    }));
    f.driver.settle(&mut f.app, task).unwrap();

    let entries = f.admission().entries;
    let lines: Vec<_> = (entries.iter())
        .map(|entry| {
            (
                entry.subject.as_str(),
                entry.verdict.as_str(),
                entry.rule.as_str(),
            )
        })
        .collect();
    assert_eq!(
        lines,
        [
            ("agent", "ask", "mode-asks"),
            ("person", "deny", "not-a-member")
        ]
    );
    assert!(entries.iter().all(|entry| entry.command == "color_net"));
}

/// A ticket the person allowed is gone stale when the request runs: its
/// refusal is a deny line for the agent.
#[test]
fn a_stale_ticket_when_the_request_runs_is_a_deny_line() {
    let mut f = manual();
    let args = color_args(&f, "#336699");
    let _answer = send(&mut f, "color_net", args);
    let ticket = the_ticket(&f);
    let person = f.app.window_subject();
    let recorded = f.app.document_state.record_answer(ticket, &person, true);
    assert_eq!(recorded, Ok(()));
    let command = AppCommandId::new("color_net").expect("an id");
    let document = format!("document={}", f.doc("b.snxsch"));
    let operands = ["at=5,0", "color=#000000", document.as_str()];
    let edited = CommandArgs::parse_operands(&command, &operands).expect("operands");
    let project = Some(f.app.document_state.projects[0].path.clone());

    let request = CommandRequest::new(command, edited);
    let ran = (f.app).run_after_approval(ticket, request, project, Origin::agent(Some(PID)));
    let task = Task::batch([ran, f.app.start_admission_lines()]);
    f.driver.settle(&mut f.app, task).unwrap();

    assert!(
        holds(&f, "color_net", "deny", "consent-stale"),
        "{:?}",
        f.decisions()
    );
}

/// #4338: an allowed request whose board moved to another project while
/// the person was asked (its tab left project B) is refused; the refusal is
/// a `consent-stale` deny line, since the ticket was opened on project B.
#[test]
fn an_answer_whose_board_moved_project_is_a_stale_consent_line() {
    let mut f = manual();
    let dir = f.dir.path().to_path_buf();
    let (board, _first, b) = board_in_two_projects(&mut f.app, &dir);
    tab_project(&mut f.app, &board, Some(b));
    let _answer = ask_add_line(&mut f.app, &board);
    let (ticket, _) = waiting(&f.app);
    tab_project(&mut f.app, &board, None);

    let answer = ApprovalAnswer::Allow;
    let answered = (f.app).update(Message::Agent(AgentMsg::ApprovalAnswered {
        ticket,
        answer,
    }));
    let task = Task::batch([answered, f.app.start_admission_lines()]);
    f.driver.settle(&mut f.app, task).unwrap();

    assert!(
        holds(&f, "add_board_graphic", "deny", "consent-stale"),
        "{:?}",
        f.decisions()
    );
}

/// An `apply_edits` placing a sheet symbol on `b.snxsch`, whose link check
/// reads the disk, sent with the project in Auto-edit; then the project's
/// mode turns to `then` before the reads land. The reply.
fn owed_edit_then(f: &mut Fixture, then: Mode) -> serde_json::Value {
    let project = f.app.document_state.projects[0].path.clone();
    owed_edit_after(f, |app| {
        app.agent.permission.project_modes.insert(project, then);
    })
}

/// [`owed_edit_then`], with `meanwhile` run on the app before the reads land.
fn owed_edit_after(f: &mut Fixture, meanwhile: impl FnOnce(&mut Signex)) -> serde_json::Value {
    let project = f.app.document_state.projects[0].path.clone();
    let modes = &mut f.app.agent.permission.project_modes;
    modes.insert(project, Mode::AutoEdit);
    let sheet = f.dir.path().join("b.snxsch");
    let revision = f.app.document_state.engines[&sheet].revision();
    let edits = json!([{"id": "place_sheet_symbol", "args": {
        "start": "100,100", "end": "120,120", "name": "Child", "file": "child.snxsch"
    }}]);
    let args = json!({"document": f.doc("b.snxsch"), "expect_revision": revision, "edits": edits});
    let text = line(&f.app, "apply_edits", args);
    let (reply, mut answer) = AgentReply::channel();
    let call = AgentCall {
        pid: Some(PID),
        input: Input::Line(text),
        reply,
    };
    let task = f.app.update(Message::Agent(AgentMsg::Request(call)));
    meanwhile(&mut f.app);
    f.driver.settle(&mut f.app, task).unwrap();
    let reply = answer.try_recv().unwrap().expect("answered");
    serde_json::from_str(&reply).expect("JSON")
}

/// Owed work met again when its reads land is a line: Manual now asks, and
/// work the mode let in before runs as owed work (D9).
#[test]
fn owed_work_met_again_is_an_allow_line() {
    let mut f = fixture();

    let reply = owed_edit_then(&mut f, Mode::Manual);

    assert_ne!(reply["status"], "refused", "{reply}");
    assert!(
        holds(&f, "apply_edits", "allow", "owed-work"),
        "{:?}",
        f.decisions()
    );
}

/// #3731: an edit waiting for its reads has applied nothing, so a ceiling
/// that drops to Manual meanwhile, and asks, lets it run as #3684 decided:
/// it applies, journaled as owed work the mode let in.
#[test]
fn an_edit_waiting_for_its_reads_still_runs_when_the_ceiling_drops_to_manual() {
    let mut f = fixture();
    ceiling_trusts_at_most(&mut f.app, Mode::FullAuto);
    let sheet = f.dir.path().join("b.snxsch");
    let started = f.app.document_state.engines[&sheet].revision();

    let reply = owed_edit_after(&mut f, |app| ceiling_trusts_at_most(app, Mode::Manual));

    assert_eq!(reply["status"], "answered", "{reply}");
    let now = f.app.document_state.engines[&sheet].revision();
    assert!(now > started, "the edit applied");
    assert!(
        holds(&f, "apply_edits", "allow", "owed-work"),
        "{:?}",
        f.decisions()
    );
}

/// Owed work denied when met again is a deny line with the rule that denied.
#[test]
fn owed_work_denied_when_met_again_is_a_deny_line() {
    let mut f = fixture();

    let reply = owed_edit_then(&mut f, Mode::Plan);

    assert_eq!(reply["status"], "refused", "{reply}");
    assert!(
        holds(&f, "apply_edits", "deny", "mode-refuses"),
        "{:?}",
        f.decisions()
    );
}
